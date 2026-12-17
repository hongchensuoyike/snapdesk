//! 平台桥接里的纯规则与几何：不碰 FFI、不写 unsafe，跨平台可单测。
//! 真正的系统调用留在平台文件里，这里只放「怎么判断」的部分。

use crate::i18n::{Key, Lang, tf, tr};
use crate::model::ModifierCombo;

pub(crate) const AX_ERR_API_DISABLED: i32 = -25211;
/// 吸附后 AX 读回 frame 与目标 frame 的允许误差（点）；超过就再做一轮 位置→尺寸 重试。
pub const APPLY_TOLERANCE: f64 = 2.0;
/// Armed 待拖拽态判定“窗口真的在移动”的最小 frame 位移（点），过滤普通点击和轻微抖动。
pub const DRAG_MOVE_THRESHOLD: f64 = 3.0;

/// 两个 frame [x, y, w, h] 四个分量的最大绝对差（点）。
pub fn frame_offset(a: [f64; 4], b: [f64; 4]) -> f64 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs()).max((a[3] - b[3]).abs())
}

/// 同一次按住鼠标期间，指针下的窗口是否发生了足够大的位移（视为在拖动窗口）。
pub fn window_dragged(start_pid: i32, start: [f64; 4], now_pid: i32, now: [f64; 4]) -> bool {
    start_pid == now_pid && frame_offset(start, now) >= DRAG_MOVE_THRESHOLD
}

/// AX 窗口列表匹配 CG 窗口边界时的相似度：四分量绝对差之和，越小越像。
pub fn frame_score(frame: [f64; 4], hint: [f64; 4]) -> f64 {
    (0..4).map(|i| (frame[i] - hint[i]).abs()).sum()
}

/// AX 设置一轮后读回的 frame 是否需要再按 位置→尺寸 重试。
pub fn needs_retry(actual: [f64; 4], target: [f64; 4]) -> bool {
    frame_offset(actual, target) > APPLY_TOLERANCE
}

/// AXError 码转成当前语言的错误文案。
pub fn ax_error_text(code: i32, lang: Lang) -> String {
    match code {
        0 => "OK".into(),
        AX_ERR_API_DISABLED => tr(lang, Key::NativeAxDisabled).into(),
        -25212 => tr(lang, Key::NativeWindowGone).into(),
        -25204 => tr(lang, Key::NativeAppNotResponding).into(),
        -25205 => tr(lang, Key::NativeUnsupportedAttr).into(),
        -25201 => tr(lang, Key::NativeAxCallFailed).into(),
        -25202 => tr(lang, Key::NativeInvalidArg).into(),
        -25214 => tr(lang, Key::NativeAxTimeout).into(),
        other => tf(lang, Key::NativeAxError, &[&other.to_string()]),
    }
}

/// CGWindowList 里的窗口能否作为指针下的吸附目标：
/// 层级 0、不透明、不属于本进程、不小于 80×50、且指针确实落在它的 bounds 里。
pub fn cg_target_eligible(
    own_pid: i32,
    pid: i32,
    layer: i32,
    alpha: f64,
    bounds: [f64; 4],
    point: (f64, f64),
) -> bool {
    if pid == own_pid || layer != 0 || alpha < 0.05 { return false; }
    let [x, y, w, h] = bounds;
    if w < 80.0 || h < 50.0 { return false; }
    point.0 >= x && point.0 < x + w && point.1 >= y && point.1 < y + h
}

/// window_bounds_of_owner 诊断查询：只收指定 owner、层级 0、不透明、至少 40×40 的窗口。
pub fn owner_window_eligible(
    own_pid: i32,
    pid: i32,
    layer: i32,
    alpha: f64,
    bounds: [f64; 4],
    owner: Option<&str>,
    wanted: &str,
) -> bool {
    pid != own_pid
        && layer == 0
        && alpha >= 0.05
        && owner == Some(wanted)
        && bounds[2] >= 40.0
        && bounds[3] >= 40.0
}

/// NSEvent 修饰键位图（devicIndependentFlags）里四个修饰键的掩码。
pub const MOD_SHIFT: u64 = 1 << 17;
pub const MOD_CONTROL: u64 = 1 << 18;
pub const MOD_OPTION: u64 = 1 << 19;
pub const MOD_COMMAND: u64 = 1 << 20;

/// 当前修饰键位图是否正好按住了 combo 要求的组合（多按的键算没按住）。
pub fn flags_for(flags: u64, combo: &ModifierCombo) -> bool {
    combo.matches(
        flags & MOD_CONTROL != 0,
        flags & MOD_OPTION != 0,
        flags & MOD_SHIFT != 0,
        flags & MOD_COMMAND != 0,
    )
}

/// 按住式快捷键的状态转换：只在状态翻转时返回 Some(新状态)，回调只触发一次。
pub fn modifier_transition(prev_active: bool, down: bool) -> Option<bool> {
    (prev_active != down).then_some(down)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_offset_and_retry_tolerance() {
        let target = [10.0, 20.0, 800.0, 600.0];
        assert_eq!(frame_offset(target, target), 0.0);
        assert_eq!(frame_offset([0.0, 0.0, 100.0, 100.0], [1.0, -2.0, 101.0, 98.0]), 2.0);
        assert!(!needs_retry([11.0, 21.0, 798.0, 602.0], target), "误差在 2pt 内视为已到位");
        assert!(needs_retry([10.0, 20.0, 1024.0, 600.0], target), "被屏幕边界夹住需要重试");
    }

    #[test]
    fn window_dragged_needs_same_pid_and_enough_movement() {
        let start = [100.0, 100.0, 800.0, 600.0];
        assert!(window_dragged(20, start, 20, [110.0, 100.0, 800.0, 600.0]));
        assert!(!window_dragged(20, start, 20, [102.0, 101.0, 800.0, 600.0]), "微小抖动不算拖动");
        assert!(!window_dragged(20, start, 21, [110.0, 100.0, 800.0, 600.0]), "不同进程的窗口不算");
    }

    #[test]
    fn frame_score_prefers_the_closest_ax_window() {
        let hint = [100.0, 100.0, 800.0, 600.0];
        let windows = [
            [0.0, 0.0, 400.0, 300.0],
            [100.0, 110.0, 800.0, 600.0],
            [120.0, 100.0, 800.0, 600.0],
        ];
        let best = windows.iter().enumerate()
            .min_by(|(_, a), (_, b)| frame_score(**a, hint).total_cmp(&frame_score(**b, hint)))
            .map(|(i, _)| i);
        assert_eq!(best, Some(1));
    }

    #[test]
    fn cg_target_filter_rejects_self_chrome_tiny_and_outside_windows() {
        let bounds = [100.0, 100.0, 800.0, 600.0];
        let point = (500.0, 400.0);
        assert!(cg_target_eligible(10, 20, 0, 1.0, bounds, point));
        assert!(!cg_target_eligible(10, 10, 0, 1.0, bounds, point), "本进程窗口（含自己的叠加层）");
        assert!(!cg_target_eligible(10, 20, 3, 1.0, bounds, point), "非 0 层级（面板/菜单栏）");
        assert!(!cg_target_eligible(10, 20, 0, 0.01, bounds, point), "几乎透明");
        assert!(!cg_target_eligible(10, 20, 0, 1.0, [100.0, 100.0, 40.0, 40.0], (110.0, 110.0)), "尺寸太小");
        assert!(!cg_target_eligible(10, 20, 0, 1.0, bounds, (50.0, 400.0)), "指针不在窗口内");
    }

    #[test]
    fn owner_window_filter_matches_diagnostic_rules() {
        let bounds = [0.0, 0.0, 500.0, 400.0];
        assert!(owner_window_eligible(1, 2, 0, 1.0, bounds, Some("Safari"), "Safari"));
        assert!(!owner_window_eligible(1, 1, 0, 1.0, bounds, Some("Safari"), "Safari"));
        assert!(!owner_window_eligible(1, 2, 1, 1.0, bounds, Some("Safari"), "Safari"));
        assert!(!owner_window_eligible(1, 2, 0, 0.0, bounds, Some("Safari"), "Safari"));
        assert!(!owner_window_eligible(1, 2, 0, 1.0, bounds, Some("Finder"), "Safari"));
        assert!(!owner_window_eligible(1, 2, 0, 1.0, [0.0, 0.0, 20.0, 20.0], Some("Safari"), "Safari"));
    }

    #[test]
    fn ax_error_text_maps_known_codes_and_formats_unknown() {
        assert_eq!(ax_error_text(0, Lang::ZhHans), "OK");
        assert_eq!(ax_error_text(-25212, Lang::ZhHans), tr(Lang::ZhHans, Key::NativeWindowGone));
        let unknown = ax_error_text(-99999, Lang::ZhHans);
        assert!(unknown.contains("-99999"), "{unknown}");
    }

    #[test]
    fn modifier_transition_fires_only_on_change() {
        assert_eq!(modifier_transition(false, true), Some(true));
        assert_eq!(modifier_transition(true, true), None);
        assert_eq!(modifier_transition(true, false), Some(false));
        assert_eq!(modifier_transition(false, false), None);
    }

    #[test]
    fn flags_for_requires_exact_modifier_combo() {
        let combo = ModifierCombo { ctrl: true, alt: true, shift: false, cmd: false };
        assert!(flags_for(MOD_CONTROL | MOD_OPTION, &combo));
        assert!(!flags_for(MOD_CONTROL, &combo));
        assert!(!flags_for(MOD_CONTROL | MOD_OPTION | MOD_SHIFT, &combo));
    }
}
