//! 顶部系统栏（macOS 菜单栏）图标与下拉菜单，以及开机自启（SMAppService）同步。
//!
//! 菜单里列出当前配置的所有分屏策略，勾选当前使用的一套；选择后直接写盘并同步给 Engine，
//! 主窗口的 main_poll 会通过 Engine::config_seq 发现外部变更并刷新界面。菜单在点击展开前
//! （MenuOpened）和每次 Engine::set_config 时重建，保证主窗口 / 桌面编辑器 / 系统栏三处状态一致。

use std::sync::{Arc, Mutex, Weak};

use rune::login_item::{self, LoginItemOptions, LoginItemStatus};
use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, WindowHandle};

use crate::engine::{Engine, LoginState};
use crate::i18n::{Key, tr};
use crate::model::{Config, display_name};
use crate::state::State;
use crate::store;

/// 与 App bundle id 保持一致，开机自启（SMAppService）和单实例都用它。
pub const APP_ID: &str = "com.xduncle.snapdesk";
const TRAY_ID: &str = "com.xduncle.snapdesk.tray";
const LAYOUT_PREFIX: &str = "layout:";

pub fn login_options() -> LoginItemOptions {
    LoginItemOptions::new().app_id(APP_ID).display_name("SnapDesk")
}

pub fn layout_action_id(id: &str) -> String { format!("{LAYOUT_PREFIX}{id}") }

/// 根据配置和开机自启状态生成系统栏菜单。
pub fn menu_items(config: &Config, login: LoginState) -> Vec<TrayItem> {
    let lang = config.lang();
    let mut items = Vec::new();
    for layout in &config.layouts {
        items.push(TrayItem::check(
            layout_action_id(&layout.id),
            display_name(layout, lang),
            layout.id == config.active,
        ));
    }
    items.push(TrayItem::Separator);
    items.push(TrayItem::check("enabled", tr(lang, Key::EnableSnap), config.enabled));
    items.push(TrayItem::action("edit", tr(lang, Key::EditCurrentLayout)));
    items.push(TrayItem::Separator);
    items.push(TrayItem::action("open", tr(lang, Key::OpenWindow)));
    let login_item = match login {
        LoginState::NeedsApproval => TrayItem::check("login", tr(lang, Key::LoginNeedsApproval), true),
        LoginState::Unavailable => TrayItem::check("login", tr(lang, Key::LoginUnavailable), false).enabled(false),
        _ => TrayItem::check("login", tr(lang, Key::Login), login.is_on()),
    };
    items.push(login_item);
    items.push(TrayItem::Separator);
    items.push(TrayItem::action("quit", tr(lang, Key::Quit)));
    items
}

/// 22pt 模板图标（1x 22px + 2x 44px）：圆角窗口轮廓 + 中间竖向分割线。
pub fn tray_icon() -> TrayIcon {
    TrayIcon::rgba(22, 22, glyph(22))
        .with_rgba(44, 44, glyph(44))
        .point_size(22.0, 22.0)
        .template(true)
}

fn glyph(size: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let n = f64::from(size);
    for y in 0..size {
        for x in 0..size {
            let mut hits = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let u = (f64::from(x) + (f64::from(sx) + 0.5) / 4.0) / n;
                    let v = (f64::from(y) + (f64::from(sy) + 0.5) / 4.0) / n;
                    if in_glyph(u, v) { hits += 1; }
                }
            }
            let a = ((hits * 255) / 16) as u8;
            rgba.extend_from_slice(&[0, 0, 0, a]);
        }
    }
    rgba
}

fn in_glyph(u: f64, v: f64) -> bool {
    let (x0, y0, x1, y1, radius) = (0.06, 0.14, 0.94, 0.86, 0.16);
    let cx = u.clamp(x0 + radius, x1 - radius);
    let cy = v.clamp(y0 + radius, y1 - radius);
    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
    let half_border = 0.045;
    let outer = d <= radius && u >= x0 && u <= x1 && v >= y0 && v <= y1;
    let inner = d <= radius - 2.0 * half_border
        && u >= x0 + 2.0 * half_border && u <= x1 - 2.0 * half_border
        && v >= y0 + 2.0 * half_border && v <= y1 - 2.0 * half_border;
    let border = outer && !inner;
    let divider = (u - 0.5).abs() <= 0.04 && v >= y0 + 0.04 && v <= y1 - 0.04;
    border || divider
}

/// 主窗口句柄的共享槽：主窗口创建后由 on_created 写入，系统栏用它把主窗口带回当前 Space。
pub type MainWindowSlot = Arc<Mutex<Option<WindowHandle>>>;

/// 在真实运行（非无窗口）时安装系统栏图标。必须在主线程调用。
pub fn install(app: AppHandle<State>, engine: &Arc<Engine>, main_window: MainWindowSlot) {
    let tooltip = tr(engine.config().lang(), Key::TrayTooltip);
    let spec = TraySpec::new(TRAY_ID, "SnapDesk", tray_icon())
        .tooltip(tooltip)
        .menu_on_primary_click(true)
        .menu(menu_items(&engine.config(), engine.login_state()));
    let weak: Weak<Engine> = Arc::downgrade(engine);
    let app_for_cb = app.clone();
    let handler = move |event: TrayEvent| match event {
        TrayEvent::Menu(id) => on_menu(&app_for_cb, &weak, &main_window, &id),
        TrayEvent::MenuOpened => {
            if let Some(engine) = weak.upgrade() { engine.refresh_tray_menu(); }
        }
        TrayEvent::Activate { token: _ } => open_main(&app_for_cb, &main_window),
        _ => {}
    };
    match Tray::new(spec, handler) {
        Ok(tray) => engine.attach_tray(Arc::new(tray)),
        Err(err) => eprintln!("snapdesk: 系统栏图标不可用：{err}"),
    }
}

/// 打开主窗口：先让仍在其它 Space（例如别的全屏 Space）的已显示窗口搬到当前 Space 并置前，
/// 再交给 Rune 的 open() 完成隐藏/最小化窗口的显示、激活与重绘。
/// 窗口隐藏时 present_on_active_space 返回 false，由 Rune 显示；主窗口的
/// collectionBehavior 已包含 MoveToActiveSpace，显示时会落到当前 Space。
fn open_main(app: &AppHandle<State>, main_window: &MainWindowSlot) {
    if let Some(handle) = main_window.lock().ok().and_then(|slot| slot.clone()) {
        let _ = crate::native::present_on_active_space(&handle);
    }
    app.open();
}

fn on_menu(app: &AppHandle<State>, weak: &Weak<Engine>, main_window: &MainWindowSlot, id: &str) {
    let Some(engine) = weak.upgrade() else { return };
    if let Some(layout_id) = id.strip_prefix(LAYOUT_PREFIX) {
        select_layout(&engine, layout_id);
        return;
    }
    match id {
        "enabled" => toggle_enabled(&engine),
        "edit" => { let cfg = engine.config(); engine.begin_edit(&cfg); }
        "open" => open_main(app, main_window),
        "login" => toggle_login(&engine),
        "quit" => app.quit(),
        _ => {}
    }
}

/// 系统栏里选择了某一套策略：取消当前会话，切换 active，写盘并同步 Engine（会刷新菜单）。
fn select_layout(engine: &Arc<Engine>, layout_id: &str) {
    let mut cfg = engine.config();
    if cfg.active == layout_id || !cfg.layouts.iter().any(|l| l.id == layout_id) { return; }
    engine.cancel();
    cfg.active = layout_id.to_string();
    save_and_sync(engine, &cfg);
}

fn toggle_enabled(engine: &Arc<Engine>) {
    let mut cfg = engine.config();
    cfg.enabled = !cfg.enabled;
    if !cfg.enabled { engine.cancel(); }
    save_and_sync(engine, &cfg);
}

fn save_and_sync(engine: &Arc<Engine>, cfg: &Config) {
    if let Err(err) = store::save(cfg) { eprintln!("snapdesk: {err}"); }
    engine.set_config(cfg);
}

/// 新版 macOS 上，从未注册过的 `SMAppService.mainAppService` 可能返回 `NotFound`；
/// 只要进程确实在 `.app` 包内运行，就按「未注册」（Disabled）处理，而不是误判成未安装。
fn normalize_status(status: LoginItemStatus, in_bundle: bool) -> LoginItemStatus {
    if status == LoginItemStatus::NotFound && in_bundle {
        LoginItemStatus::Disabled
    } else {
        status
    }
}

/// 当前可执行文件是否位于 `.app` 包内（`.../Foo.app/Contents/MacOS/foo`）。
fn running_in_app_bundle() -> bool {
    std::env::current_exe()
        .map(|path| path.components().any(|c| c.as_os_str().to_string_lossy().ends_with(".app")))
        .unwrap_or(false)
}

/// 启动时按配置里的「开机自启」偏好同步系统登录项（可能阻塞，放到后台线程）。
pub fn sync_login_on_startup(engine: Arc<Engine>) {
    let options = login_options();
    let mut status = normalize_status(login_item::status_with(&options), running_in_app_bundle());
    let want = engine.config().launch_at_login;
    if status == LoginItemStatus::NotFound || !status.is_supported() {
        engine.set_login_state(LoginState::from_status(status));
        return;
    }
    let enabled = matches!(status, LoginItemStatus::Enabled | LoginItemStatus::RequiresApproval);
    if want && status == LoginItemStatus::Disabled {
        match login_item::enable_with(&options) {
            Ok(next) => status = next,
            Err(err) => {
                eprintln!("snapdesk: 开启开机自启失败：{err}");
                status = login_item::status_with(&options);
            }
        }
    } else if !want && enabled {
        match login_item::disable_with(&options) {
            Ok(next) => status = next,
            Err(err) => {
                eprintln!("snapdesk: 关闭开机自启失败：{err}");
                status = login_item::status_with(&options);
            }
        }
    }
    engine.set_login_state(LoginState::from_status(status));
}

/// 系统栏里点「开机自启」：切换偏好并异步写系统登录项，完成后刷新勾选状态。
fn toggle_login(engine: &Arc<Engine>) {
    let next = !engine.login_state().is_on();
    let mut cfg = engine.config();
    cfg.launch_at_login = next;
    save_and_sync(engine, &cfg);
    let engine_bg = engine.clone();
    std::thread::spawn(move || {
        let options = login_options();
        let status = match login_item::set_enabled_with(next, &options) {
            Ok(status) => status,
            Err(err) => {
                eprintln!("snapdesk: 切换开机自启失败：{err}");
                login_item::status_with(&options)
            }
        };
        engine_bg.set_login_state(LoginState::from_status(status));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;

    #[test]
    fn menu_lists_every_layout_with_active_checked() {
        let mut cfg = Config::default();
        cfg.active = "preset-quad".into();
        let items = menu_items(&cfg, LoginState::Enabled);
        let checks: Vec<(String, bool)> = items.iter().filter_map(|item| match item {
            TrayItem::Check { id, label, checked, .. } if id.starts_with(LAYOUT_PREFIX) => {
                Some((label.clone(), *checked))
            }
            _ => None,
        }).collect();
        assert_eq!(checks.len(), preset_layouts().len());
        assert_eq!(checks.iter().filter(|(_, c)| *c).count(), 1);
        assert!(checks.iter().any(|(label, c)| label == "四宫格" && *c));
    }

    #[test]
    fn login_item_reflects_state_and_approval_hint() {
        let cfg = Config::default();
        let find_login = |state| menu_items(&cfg, state).into_iter().find_map(|item| match item {
            TrayItem::Check { id, label, checked, .. } if id == "login" => Some((label, checked)),
            _ => None,
        }).unwrap();
        assert_eq!(find_login(LoginState::Enabled), ("开机自启".into(), true));
        assert_eq!(find_login(LoginState::Disabled), ("开机自启".into(), false));
        let (label, checked) = find_login(LoginState::NeedsApproval);
        assert!(label.contains("批准"));
        assert!(checked);
        let unavailable = menu_items(&cfg, LoginState::Unavailable).into_iter().any(|item| matches!(
            item, TrayItem::Check { id, enabled: false, checked: false, .. } if id == "login"
        ));
        assert!(unavailable);
    }

    #[test]
    fn tray_icon_has_drawn_pixels_in_both_representations() {
        for size in [22u32, 44u32] {
            let bytes = if size == 22 { glyph(22) } else { glyph(44) };
            assert_eq!(bytes.len(), (size * size * 4) as usize);
            let opaque = bytes.chunks_exact(4).filter(|p| p[3] > 0).count();
            let transparent = bytes.chunks_exact(4).filter(|p| p[3] == 0).count();
            assert!(opaque > 20 && transparent > 20, "size {size}: {opaque} opaque / {transparent} transparent");
        }
        let icon = tray_icon();
        let _ = icon;
    }

    #[test]
    fn menu_follows_config_language_and_preset_display_names() {
        let mut cfg = Config::default();
        cfg.language = "en".into();
        cfg.active = "preset-quad".into();
        let items = menu_items(&cfg, LoginState::Enabled);
        let labels: Vec<String> = items.iter().filter_map(|item| match item {
            TrayItem::Check { label, .. } | TrayItem::Action { label, .. } => Some(label.clone()),
            _ => None,
        }).collect();
        assert!(labels.iter().any(|l| l == "Quad Grid"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "Enable snapping"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "Quit SnapDesk"), "{labels:?}");
        assert!(!labels.iter().any(|l| l.contains("退出")), "{labels:?}");
    }

    #[test]
    fn not_found_inside_app_bundle_is_treated_as_unregistered() {
        assert_eq!(normalize_status(LoginItemStatus::NotFound, true), LoginItemStatus::Disabled);
        assert_eq!(normalize_status(LoginItemStatus::NotFound, false), LoginItemStatus::NotFound);
        assert_eq!(normalize_status(LoginItemStatus::Unsupported, true), LoginItemStatus::Unsupported);
        assert_eq!(normalize_status(LoginItemStatus::Enabled, true), LoginItemStatus::Enabled);
    }

    #[test]
    fn login_state_maps_rune_status() {
        assert_eq!(LoginState::from_status(LoginItemStatus::Enabled), LoginState::Enabled);
        assert_eq!(LoginState::from_status(LoginItemStatus::Disabled), LoginState::Disabled);
        assert_eq!(LoginState::from_status(LoginItemStatus::RequiresApproval), LoginState::NeedsApproval);
        assert_eq!(LoginState::from_status(LoginItemStatus::NotFound), LoginState::Unavailable);
        assert_eq!(LoginState::from_status(LoginItemStatus::Unsupported), LoginState::Unavailable);
        assert!(!LoginState::Unknown.is_on());
    }
}
