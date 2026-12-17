//! SnapDesk 入口：一个 Rune 主窗口 + 每块屏幕一块点击穿透的叠加层 + 全局按住快捷键。

use std::sync::Arc;

use rune::{
    App, AppSpec, Display, DisplayTarget, GlobalShortcutEvent, KeyPolicy, MacWindowOptions, OverlayInput,
    OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, RunOptions, Tx, WindowSpec,
};

use snapdesk::edit_overlay::{EditorUiState, EditorView, editor_on_key, editor_overlay_poll, editor_overlay_view};
use snapdesk::engine::{DisplayInfo, Engine};
use snapdesk::menubar;
use snapdesk::model::{Config, modifier_combo};
use snapdesk::native;
use snapdesk::overlay_view::{OverlayUiState, OverlayView, overlay_poll, overlay_view};
use snapdesk::state::{State, main_poll};
use snapdesk::store::{self, ConfigStore};
use snapdesk::ui::main_view;

fn hotkey_handler(s: &mut State, ev: GlobalShortcutEvent, _tx: &mut Tx) { s.on_hotkey(ev); }

fn scene_default(_: &mut State) {}
fn scene_focus(s: &mut State) { s.apply_scene("focus"); }
fn scene_custom(s: &mut State) { s.apply_scene("custom"); }
fn scene_denied(s: &mut State) { s.apply_scene("denied"); }
fn scene_disabled(s: &mut State) { s.apply_scene("disabled"); }
fn scene_snapped(s: &mut State) { s.apply_scene("snapped"); }
fn scene_failed(s: &mut State) { s.apply_scene("failed"); }

const SCENES: &[(&str, fn(&mut State))] = &[
    ("default", scene_default),
    ("focus", scene_focus),
    ("custom", scene_custom),
    ("denied", scene_denied),
    ("disabled", scene_disabled),
    ("snapped", scene_snapped),
    ("failed", scene_failed),
];

/// 把 Rune 的 Display 转成引擎需要的两套坐标：
/// - frame：全局左上原点的屏幕边界（点，CGDisplayBounds），用于叠加层本地坐标与最终吸附目标；
/// - work：叠加层本地点坐标里的工作区（不含菜单栏和 Dock）。
fn display_info(index: usize, d: &Display) -> DisplayInfo {
    let native = d.native_bounds();
    let ((wx, wy), (ww, wh)) = d.work_area();
    let scale = if d.scale.is_finite() && d.scale > 0.0 { d.scale } else { 1.0 };
    let to_pt = |v: f64| (v / scale) as f32;
    let work = [to_pt((wx - d.position.0) as f64), to_pt((wy - d.position.1) as f64), to_pt(ww as f64), to_pt(wh as f64)];
    DisplayInfo { index, key: format!("display-{index}"), frame: native, work, scale, primary: d.primary }
}

fn overlay_spec(info: &DisplayInfo, display: &Display) -> OverlaySpec<OverlayUiState> {
    let target = display.id.clone().map_or(DisplayTarget::Primary, DisplayTarget::Id);
    let size = (info.frame[2].max(1.0) as f32, info.frame[3].max(1.0) as f32);
    OverlaySpec::new("snapdesk-overlay", size, overlay_view)
        .options(OverlayOptions {
            display: target,
            placement: Some(OverlayPlacement::FullScreen),
            level: OverlayLevel::AboveStatus,
            input: OverlayInput::None,
            keys: KeyPolicy::None,
            exclude_from_capture: true,
            prewarm: true,
            ..Default::default()
        })
        .poll(overlay_poll)
}

/// 桌面全屏编辑器叠加层：只有进入编辑模式时才会显示，是独立的交互式 overlay；
/// 吸附叠加层仍然是点击穿透、不接收按键的 OverlaySpec。
fn editor_overlay_spec(info: &DisplayInfo, display: &Display) -> OverlaySpec<EditorUiState> {
    let target = display.id.clone().map_or(DisplayTarget::Primary, DisplayTarget::Id);
    let size = (info.frame[2].max(1.0) as f32, info.frame[3].max(1.0) as f32);
    OverlaySpec::new("snapdesk-editor", size, editor_overlay_view)
        .options(OverlayOptions {
            display: target,
            placement: Some(OverlayPlacement::FullScreen),
            level: OverlayLevel::AboveStatus,
            input: OverlayInput::All,
            keys: KeyPolicy::OnDemand,
            exclude_from_capture: true,
            prewarm: true,
            ..Default::default()
        })
        .poll(editor_overlay_poll)
        .on_key(editor_on_key)
}

/// NSWindow.CollectionBehavior：显示到当前激活的 Space，且可与其它 App 的全屏 Space 共存。
const MAIN_COLLECTION_BEHAVIOR: usize = (1 << 1) | (1 << 8);

fn main_spec() -> AppSpec<State> {
    AppSpec {
        min_size: Some((1100.0, 760.0)),
        scenes: SCENES,
        poll: Some(main_poll),
        ..AppSpec::without_init("SnapDesk", (1140.0, 790.0), main_view)
    }
}

fn main() {
    // 用 Rune 的公开判断（解析 --snap/--tree/--script/... 等无窗口工具参数，包括上游以后新增的），
    // 不再在 App 里维护一份容易漏更新的参数表。无窗口模式不创建叠加层、不读写真实配置，
    // 只用内置预设渲染主界面。注意 release 构建需 Rune 的 tooling/hot 特性才启用参数解析。
    let headless = rune::is_headless();
    // 非打包运行时保证只跑一个实例（第二次启动会把请求交给已有实例并退出）；
    // 无窗口快照不参与单实例，避免正式版开着时没法生成快照。
    if !headless && !rune::single_instance("com.xduncle.snapdesk") { return; }
    // 配置只加载一次，之后由共享的 ConfigStore 统一读写；无窗口模式只用内存默认配置。
    let loaded = if headless { Config::default() } else { store::load() };
    let config_store = if headless {
        ConfigStore::in_memory(loaded)
    } else {
        ConfigStore::at_path(loaded, store::config_path())
    };
    let engine = Engine::with_store(config_store.clone());
    let factory_engine = engine.clone();
    // 仅在无窗口工具模式下跳过叠加层和 keep_running；真实运行会把所有屏幕的叠加层挂到主 App 上。
    // accessory=true：macOS 以菜单栏应用运行，不显示底部 Dock 图标，顶部状态栏图标仍可打开主窗口。
    rune::run_windows_with(RunOptions { accessory: !headless }, move |displays: &[Display]| {
        let hotkey = config_store.snapshot().hotkey;
        let modifier_only = modifier_combo(&hotkey);
        let init_engine = factory_engine.clone();
        // 默认快捷键是纯修饰键 ⌃⌥：用 NSEvent FlagsChanged 监听（没有普通按键可交给 Carbon）。
        // 如果用户在 config.json 里改成了带普通按键的组合（如 ctrl+alt+space），仍走 Rune 的 Carbon 快捷键。
        let mut app = App::new_with(main_spec(), move || State::new(init_engine.clone(), headless));
        if modifier_only.is_none() {
            app = app.global_shortcut_hold(&hotkey, hotkey_handler);
        }
        let mut app = if headless { app } else { app.keep_running() };
        if let Some(combo) = modifier_only {
            if !headless {
                let trigger_engine = factory_engine.clone();
                native::install_modifier_hold(combo, Arc::new(move |down: bool| {
                    if down { trigger_engine.shortcut_pressed(); } else { trigger_engine.shortcut_released(); }
                }));
            }
        }
        if !headless {
            for (index, display) in displays.iter().enumerate() {
                let info = display_info(index, display);
                let state = OverlayUiState { engine: factory_engine.clone(), display: index, view: OverlayView::default() };
                let handle = app.overlay(overlay_spec(&info, display), state);
                factory_engine.add_overlay(info.clone(), handle);
                let edit_state = EditorUiState { engine: factory_engine.clone(), display: index, view: EditorView::default() };
                let edit_handle = app.overlay(editor_overlay_spec(&info, display), edit_state);
                factory_engine.add_editor_overlay(info, edit_handle);
            }
        }
        let app_handle = app.handle();
        // 配置一变化就唤醒主窗口同步视图（系统栏、桌面编辑器修改后不必等下一次 poll）。
        // AppHandle::update_if 把闭包排到 UI 线程按序执行；与主窗口自己的提交重复时
        // sync_store 看到 seq 已一致返回 false，不会多画一帧。
        if !headless {
            let wake = app_handle.clone();
            config_store.subscribe(Arc::new(move || {
                wake.update_if(|s: &mut State, _tx| s.sync_store());
            }));
        }
        // 主窗口句柄留给系统栏的「打开 SnapDesk 窗口」：把已经显示在其他 Space 的窗口
        // 同步搬到当前 Space 并置前（无窗口模式不会触发 on_created，也不安装系统栏）。
        let main_window: menubar::MainWindowSlot = Arc::new(std::sync::Mutex::new(None));
        let main_window_slot = main_window.clone();
        // 主窗口跟随当前 Space（包括其它 App 的全屏 Space）：MoveToActiveSpace(1<<1)
        // | FullScreenAuxiliary(1<<8)。默认的 Managed 会把窗口留在启动/上次显示时的 Space。
        let main_window_spec = WindowSpec::from_app("main", app)
            .macos_window(MacWindowOptions::default().collection_behavior(MAIN_COLLECTION_BEHAVIOR))
            .on_created(move |window| {
                if let Ok(mut slot) = main_window_slot.lock() { *slot = Some(window); }
            });
        // 顶部系统栏图标 + 下拉策略菜单；开机自启在后台线程同步，避免阻塞首帧。
        if !headless {
            let tray = menubar::install(app_handle, factory_engine.clone(), config_store.clone(), main_window);
            std::thread::spawn(move || menubar::sync_login_on_startup(tray));
        }
        vec![main_window_spec]
    });
}
