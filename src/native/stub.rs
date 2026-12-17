//! 非 macOS 平台的空实现（本项目只面向 macOS 桌面）。

use crate::i18n::{Key, Lang, tr};

#[derive(Clone, Debug)]
pub struct SnapOk {
    pub app: String,
    pub actual: [f64; 4],
}

pub type SnapResult = Result<SnapOk, String>;

pub fn is_trusted() -> bool { false }
pub fn prompt_trust() -> bool { false }
pub fn open_accessibility_settings() {}
pub fn pointer_top_left() -> (f64, f64) { (0.0, 0.0) }
pub fn left_mouse_down() -> bool { false }
pub fn shift_down() -> bool { false }
pub fn system_language_tag() -> String { "en-US".into() }
#[derive(Clone, Debug)]
pub struct TargetWindow {
    pub pid: i32,
    pub bounds: [f64; 4],
    pub owner: String,
}

pub fn target_at(_point: (f64, f64), _lang: Lang) -> Option<TargetWindow> { None }
pub fn snap_target(_target: &TargetWindow, _frame: [f64; 4], lang: Lang) -> SnapResult {
    Err(tr(lang, Key::NativeOnlyMacos).into())
}
pub fn snap_under_pointer(_point: (f64, f64), _target: [f64; 4], lang: Lang) -> SnapResult {
    Err(tr(lang, Key::NativeOnlyMacos).into())
}
pub fn frontmost_app_name(lang: Lang) -> String { tr(lang, Key::Window).into() }

pub fn window_bounds_of_owner(_owner: &str) -> Vec<[f64; 4]> { Vec::new() }
pub fn install_modifier_hold(_combo: crate::model::ModifierCombo, _callback: std::sync::Arc<dyn Fn(bool) + Send + Sync + 'static>) {}
pub fn present_on_active_space(_window: &rune::WindowHandle) -> bool { false }
