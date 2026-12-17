//! 主界面里复用的小组件：圆点、按钮、键帽、迷你布局图标。

use rune::{Color, Cursor, El, el, row, text};

use crate::ui::theme::{Palette, alpha, font, srgb, white};

pub fn dot(color: Color, size: f32) -> El {
    el().size(size, size).radius(size * 0.5).fill(color)
}

/// 4 个小方块组成的「分屏」图标；右上块用强调色点亮。
pub fn snap_glyph(p: &Palette, size: f32) -> El {
    let gap = size * 0.1;
    let cell = (size - gap) * 0.5;
    let (a, b, c, d) = (
        alpha(p.accent, 0.95), alpha(p.accent, 0.45), alpha(p.text, 0.55), alpha(p.text, 0.32),
    );
    let mut icon = el().size(size, size);
    if size < 14.0 { return icon; }
    icon = icon
        .child(el().absolute(0.0, 0.0).size(cell, cell).radius(cell * 0.24).fill(b))
        .child(el().absolute(cell + gap, 0.0).size(cell, cell).radius(cell * 0.24).fill(a))
        .child(el().absolute(0.0, cell + gap).size(cell, cell).radius(cell * 0.24).fill(c));
    icon.child(el().absolute(cell + gap, cell + gap).size(cell, cell).radius(cell * 0.24).fill(d))
}

pub fn secondary_button(key: &str, label: &str, p: &Palette) -> El {
    row().key(key).role("button").label(label).focusable(true).h(32.0).px(11.0).radius(8.0).center_y().gap(6.0)
        .fill(p.card).border(1.0, p.border_strong).hover_fill(p.card_hover).cursor(Cursor::Pointer)
        .child(text(label).font(font(12.0, 620.0)).color(p.text))
}

pub fn primary_button(key: &str, label: &str, p: &Palette) -> El {
    row().key(key).role("button").label(label).focusable(true).h(34.0).px(14.0).radius(9.0).center().gap(7.0)
        .fill(p.accent).hover_fill(srgb(146, 172, 255)).cursor(Cursor::Pointer)
        .child(text(label).font(font(12.5, 680.0)).color(p.on_accent))
}

/// 快捷键键帽，例如 ⌃⌥。做得很安静：只有一点填充和细描边。
pub fn keycap(label: &str, p: &Palette) -> El {
    row().key("hotkey-keycap").h(24.0).px(8.0).radius(7.0).center().fill(srgb(25, 27, 33)).border(1.0, white(0.04))
        .child(text(label).font(font(12.0, 620.0)).color(p.text_dim))
}

pub fn percent_text(z: &crate::model::Zone) -> String {
    format!("宽 {:.0}% · 高 {:.0}%", z.w * 100.0, z.h * 100.0)
}
