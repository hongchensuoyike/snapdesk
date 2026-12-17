//! SnapDesk 入口：一个 Rune 主窗口 + 每块屏幕一块点击穿透的叠加层 + 全局按住快捷键。

use std::sync::Arc;

use rune::{
    App, AppSpec, Display, DisplayTarget, GlobalShortcutEvent, KeyPolicy, OverlayInput, OverlayLevel,
    OverlayOptions, OverlayPlacement, OverlaySpec, RunOptions, Tx, WindowSpec,
};

use snapdesk::engine::{DisplayInfo, Engine};
use snapdesk::model::{Config, modifier_combo};
use snapdesk::native;
use snapdesk::overlay_view::{OverlayUiState, OverlayView, overlay_poll, overlay_view};
use snapdesk::state::{State, main_poll};
use snapdesk::store;
use snapdesk::ui::main_view;

/// Rune 的无窗口工具参数（--snap/--tree/...）出现时按无窗口模式运行：
/// 不创建叠加层、不读写真实配置，只用内置预设渲染主界面。
fn is_headless() -> bool {
    std::env::args().skip(1).any(|a| {
        matches!(a.as_str(),
            "--snap" | "--tree" | "--script" | "--list-scenes" | "--list-windows" | "--trace" | "--strip"
            | "--video" | "--html" | "--desktop" | "--first-pixels" | "--window")
    })
}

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

fn main_spec() -> AppSpec<State> {
    AppSpec {
        min_size: Some((1100.0, 760.0)),
        scenes: SCENES,
        poll: Some(main_poll),
        ..AppSpec::without_init("SnapDesk", (1140.0, 790.0), main_view)
    }
}

fn main() {
    let headless = is_headless();
    // 非打包运行时保证只跑一个实例（第二次启动会把请求交给已有实例并退出）；
    // 无窗口快照不参与单实例，避免正式版开着时没法生成快照。
    if !headless && !rune::single_instance("com.xduncle.snapdesk") { return; }
    let engine = Engine::new();
    let factory_engine = engine.clone();
    // 仅在无窗口工具模式下跳过叠加层和 keep_running；真实运行会把所有屏幕的叠加层挂到主 App 上。
    rune::run_windows_with(RunOptions { accessory: false }, move |displays: &[Display]| {
        let loaded = if headless { Config::default() } else { store::load() };
        let hotkey = loaded.hotkey.clone();
        let modifier_only = modifier_combo(&hotkey);
        factory_engine.set_config(&loaded);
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
                factory_engine.add_overlay(info, handle);
            }
        }
        vec![WindowSpec::from_app("main", app)]
    });
}
