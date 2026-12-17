//! 顶部系统栏（macOS 菜单栏）图标与下拉菜单，以及开机自启（SMAppService）同步。
//!
//! 菜单里列出当前配置的所有分屏策略，勾选当前使用的一套。配置修改统一走共享的 ConfigStore，
//! TrayController 订阅它的变更回调来重建菜单，主窗口 poll 通过 ConfigStore::seq 发现外部修改。
//! 后台线程（开机自启同步）只记录登录项状态，不直接操作 AppKit；菜单在下次展开前刷新。

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use rune::login_item::{self, LoginItemOptions, LoginItemStatus};
use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, WindowHandle};

use crate::engine::Engine;
use crate::i18n::{Key, tr};
use crate::model::{Config, display_name};
use crate::state::State;
use crate::store::ConfigStore;

/// 与 App bundle id 保持一致，开机自启（SMAppService）和单实例都用它。
pub const APP_ID: &str = "com.xduncle.snapdesk";
const TRAY_ID: &str = "com.xduncle.snapdesk.tray";
const LAYOUT_PREFIX: &str = "layout:";

/// 开机自启在系统里的当前状态（供系统栏菜单勾选/提示）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginState {
    Unknown,
    Enabled,
    Disabled,
    NeedsApproval,
    Unavailable,
}

impl LoginState {
    pub fn from_status(status: LoginItemStatus) -> Self {
        match status {
            LoginItemStatus::Enabled => Self::Enabled,
            LoginItemStatus::Disabled => Self::Disabled,
            LoginItemStatus::RequiresApproval => Self::NeedsApproval,
            LoginItemStatus::NotFound | LoginItemStatus::Unsupported => Self::Unavailable,
        }
    }

    pub fn is_on(self) -> bool { matches!(self, Self::Enabled | Self::NeedsApproval) }

    fn code(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Enabled => 1,
            Self::Disabled => 2,
            Self::NeedsApproval => 3,
            Self::Unavailable => 4,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Enabled,
            2 => Self::Disabled,
            3 => Self::NeedsApproval,
            4 => Self::Unavailable,
            _ => Self::Unknown,
        }
    }
}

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

/// 系统栏控制器：拥有托盘图标与开机自启状态，并订阅 ConfigStore 保持菜单与配置一致。
pub struct TrayController {
    tray: OnceLock<Arc<Tray>>,
    login: AtomicU8,
    store: Arc<ConfigStore>,
    engine: Weak<Engine>,
}

impl TrayController {
    fn state(&self) -> LoginState { LoginState::from_code(self.login.load(Ordering::SeqCst)) }

    /// 重建系统栏菜单。只能在主线程调用（配置变更回调、MenuOpened、主线程里的菜单操作）。
    fn refresh_menu(&self) {
        let Some(tray) = self.tray.get() else { return };
        let items = menu_items(&self.store.snapshot(), self.state());
        tray.set_menu(items);
    }

    /// 主线程上更新登录项状态并立即刷新菜单。
    fn set_login_on_main(&self, state: LoginState) {
        self.login.store(state.code(), Ordering::SeqCst);
        self.refresh_menu();
    }

    /// 后台线程只记录系统登录项状态，不碰 AppKit；菜单会在下次展开前（MenuOpened）刷新。
    fn set_login_from_bg(&self, state: LoginState) { self.login.store(state.code(), Ordering::SeqCst); }
}

/// 在真实运行（非无窗口）时安装系统栏图标，并订阅配置变更。必须在主线程调用。
pub fn install(
    app: AppHandle<State>,
    engine: Arc<Engine>,
    store: Arc<ConfigStore>,
    main_window: MainWindowSlot,
) -> Arc<TrayController> {
    let controller = Arc::new(TrayController {
        tray: OnceLock::new(),
        login: AtomicU8::new(LoginState::Unknown.code()),
        engine: Arc::downgrade(&engine),
        store: store.clone(),
    });
    let tooltip = tr(store.snapshot().lang(), Key::TrayTooltip);
    let spec = TraySpec::new(TRAY_ID, "SnapDesk", tray_icon())
        .tooltip(tooltip)
        .menu_on_primary_click(true)
        .menu(menu_items(&store.snapshot(), controller.state()));
    let weak = Arc::downgrade(&controller);
    let app_for_cb = app.clone();
    let main_for_cb = main_window.clone();
    let handler = move |event: TrayEvent| match event {
        TrayEvent::Menu(id) => {
            if let Some(ctrl) = weak.upgrade() { on_menu(&app_for_cb, &ctrl, &main_for_cb, &id); }
        }
        TrayEvent::MenuOpened => {
            if let Some(ctrl) = weak.upgrade() { ctrl.refresh_menu(); }
        }
        TrayEvent::Activate { token: _ } => open_main(&app_for_cb, &main_for_cb),
        _ => {}
    };
    match Tray::new(spec, handler) {
        Ok(tray) => {
            let _ = controller.tray.set(Arc::new(tray));
            let ctrl = controller.clone();
            store.subscribe(Arc::new(move || ctrl.refresh_menu()));
        }
        Err(err) => eprintln!("snapdesk: 系统栏图标不可用：{err}"),
    }
    controller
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

fn on_menu(app: &AppHandle<State>, tray: &Arc<TrayController>, main_window: &MainWindowSlot, id: &str) {
    if let Some(layout_id) = id.strip_prefix(LAYOUT_PREFIX) {
        select_layout(tray, layout_id);
        return;
    }
    match id {
        "enabled" => toggle_enabled(tray),
        "edit" => {
            if let Some(engine) = tray.engine.upgrade() {
                let cfg = tray.store.snapshot();
                engine.begin_edit(&cfg);
            }
        }
        "open" => open_main(app, main_window),
        "login" => toggle_login(tray),
        "quit" => app.quit(),
        _ => {}
    }
}

/// 系统栏里的配置写入失败：除了日志，还把错误放到主窗口状态行，避免用户点了菜单却毫无反馈。
fn report_store_error(tray: &TrayController, err: String) {
    eprintln!("snapdesk: {err}");
    if let Some(engine) = tray.engine.upgrade() {
        engine.report_error(err);
    }
}

/// 系统栏里选择了某一套策略：取消当前会话，切换 active；落盘与菜单刷新由 ConfigStore 统一完成。
fn select_layout(tray: &TrayController, layout_id: &str) {
    let cfg = tray.store.snapshot();
    if cfg.active == layout_id || !cfg.layouts.iter().any(|l| l.id == layout_id) { return; }
    if let Some(engine) = tray.engine.upgrade() { engine.cancel(); }
    if let Err(err) = tray.store.update(|c| c.active = layout_id.to_string()) {
        report_store_error(tray, err);
    }
}

fn toggle_enabled(tray: &TrayController) {
    let enable = !tray.store.snapshot().enabled;
    if let Err(err) = tray.store.update(|c| c.enabled = enable) {
        report_store_error(tray, err);
        return;
    }
    if !enable {
        if let Some(engine) = tray.engine.upgrade() { engine.cancel(); }
    }
}

/// 启动时按配置里的「开机自启」偏好同步系统登录项（可能阻塞，放到后台线程）。
/// 只更新登录项状态，不操作托盘菜单（后台线程不碰 AppKit）。
pub fn sync_login_on_startup(tray: Arc<TrayController>) {
    let options = login_options();
    let mut status = login_item::status_with(&options);
    let want = tray.store.snapshot().launch_at_login;
    if status == LoginItemStatus::NotFound || !status.is_supported() {
        tray.set_login_from_bg(LoginState::from_status(status));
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
    tray.set_login_from_bg(LoginState::from_status(status));
}

/// 系统栏里点「开机自启」：切换偏好（先落盘），主线程先乐观刷新勾选，再异步写系统登录项；
/// 后台线程完成后只记录真实状态，菜单在下次展开前刷新。
fn toggle_login(tray: &Arc<TrayController>) {
    let next = !tray.state().is_on();
    if let Err(err) = tray.store.update(|c| c.launch_at_login = next) {
        report_store_error(tray, err);
        return;
    }
    tray.set_login_on_main(if next { LoginState::Enabled } else { LoginState::Disabled });
    let ctrl = tray.clone();
    std::thread::spawn(move || {
        let options = login_options();
        let status = match login_item::set_enabled_with(next, &options) {
            Ok(status) => status,
            Err(err) => {
                eprintln!("snapdesk: 切换开机自启失败：{err}");
                login_item::status_with(&options)
            }
        };
        ctrl.set_login_from_bg(LoginState::from_status(status));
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
    fn tray_save_failure_is_reported_to_main_window_status() {
        let blocker = std::env::temp_dir().join(format!("snapdesk-tray-fail-{}", std::process::id()));
        let _ = std::fs::remove_file(&blocker);
        std::fs::write(&blocker, b"x").unwrap();
        let store = ConfigStore::at_path(Config::default(), blocker.join("config.json"));
        let engine = Engine::with_store(store.clone());
        let tray = Arc::new(TrayController {
            tray: OnceLock::new(),
            login: AtomicU8::new(LoginState::Unknown.code()),
            store: store.clone(),
            engine: Arc::downgrade(&engine),
        });
        toggle_enabled(&tray);
        let result = engine.result();
        assert!(!result.ok && !result.message.is_empty(), "写盘失败应把错误交给主窗口状态行: {result:?}");
        assert!(store.snapshot().enabled, "写盘失败时配置保持原样");
        let _ = std::fs::remove_file(&blocker);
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
