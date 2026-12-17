//! 主区卡片：全屏编辑入口 + 两步吸附说明。不再重复画区域预览，左侧列表缩略图已承担识别。

use rune::{Color, Cursor, El, col, el, row, text};

use crate::i18n::{Key, tr};
use crate::model::hotkey_label;
use crate::state::State;
use crate::ui::theme::{Palette, alpha, font, srgb, white};
use crate::ui::widgets::keycap;

/// 主操作卡：当前策略的全屏编辑入口。
pub fn edit_cta(s: &State, p: &Palette) -> El {
    let button = row().key("desktop-edit").role("button").label(tr(s.lang, Key::EditOnDesktopLabel)).focusable(true)
        .size(132.0, 40.0).center().radius(10.0)
        .fill(p.accent).hover_fill(srgb(146, 172, 255)).cursor(Cursor::Pointer)
        .on_press(|s: &mut State| s.edit_on_desktop())
        .child(text(tr(s.lang, Key::EditOnDesktop)).font(font(13.0, 680.0)).color(p.on_accent));

    let copy = col().grow(1.0).min_w(0.0).gap(6.0)
        .child(text(tr(s.lang, Key::EditCurrentLayout)).font(font(16.0, 620.0)).color(p.text).max_lines(1))
        .child(text(tr(s.lang, Key::EditHint)).font(font(12.5, 450.0)).color(p.text_dim).wrap());

    row().key("edit-cta").w_full().min_h(150.0).pl(24.0).pr(24.0).py(26.0).gap(22.0).center_y()
        .radius(16.0).gradient(srgb(24, 27, 34), srgb(20, 22, 27)).border(1.0, p.border_strong)
        .child(icon_tile(p))
        .child(copy)
        .child(button)
}

fn icon_tile(p: &Palette) -> El {
    let stroke = srgb(169, 188, 255);
    let monitor = el().absolute(16.0, 21.0).size(34.0, 24.0).radius(4.0).border(1.8, stroke)
        .child(el().absolute(10.4, 0.0).size(1.8, 24.0).fill(stroke))
        .child(el().absolute(8.4, 9.5).size(5.0, 5.0).radius(2.5).fill(stroke));
    el().size(66.0, 66.0).radius(16.0).fill(alpha(p.accent, 0.11)).border(1.0, alpha(p.accent, 0.22))
        .child(monitor)
}

/// 两步吸附说明卡：按住拖动窗口 → 松开自动吸附。
pub fn snap_guide(s: &State, p: &Palette) -> El {
    let hk = hotkey_label(&s.config.hotkey);
    let step1 = col().grow(1.0).min_w(0.0).gap(7.0)
        .child(row().gap(10.0).center_y()
            .child(step_badge("1", alpha(p.accent, 0.15), alpha(p.accent, 0.34), srgb(169, 188, 255)))
            .child(keycap(&hk, p))
            .child(text(tr(s.lang, Key::GuideStep1Title)).font(font(13.5, 600.0)).color(srgb(232, 234, 241)).max_lines(1).grow(1.0).min_w(0.0)))
        .child(row().pl(32.0)
            .child(text(tr(s.lang, Key::GuideStep1Body)).font(font(11.5, 450.0)).color(p.text_faint).wrap()));

    let step2 = col().grow(1.0).min_w(0.0).gap(7.0)
        .child(row().gap(10.0).center_y()
            .child(step_badge("2", alpha(p.green, 0.13), alpha(p.green, 0.34), srgb(143, 227, 189)))
            .child(text(tr(s.lang, Key::GuideStep2Title)).font(font(13.5, 600.0)).color(srgb(232, 234, 241)).max_lines(1).grow(1.0).min_w(0.0)))
        .child(row().pl(32.0)
            .child(text(tr(s.lang, Key::GuideStep2Body)).font(font(11.5, 450.0)).color(p.text_faint).wrap()));

    row().key("snap-guide").w_full().min_h(132.0).pl(24.0).pr(24.0).py(24.0).gap(20.0).center_y()
        .radius(16.0).fill(p.panel).border(1.0, p.border_strong)
        .child(step1)
        .child(el().w(1.0).h(72.0).fill(white(0.05)))
        .child(step2)
}

fn step_badge(label: &str, fill: Color, border: Color, color: Color) -> El {
    row().size(22.0, 22.0).radius(11.0).center().fill(fill).border(1.0, border)
        .child(text(label).font(font(11.0, 700.0)).color(color))
}
