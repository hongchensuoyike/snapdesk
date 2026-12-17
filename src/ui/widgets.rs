//! 主界面里复用的小组件：圆点、按钮、键帽、迷你布局图标。

use rune::{Color, Cursor, El, el, row, text};

use crate::ui::theme::{Palette, alpha, font, white};

pub fn dot(color: Color, size: f32) -> El {
    el().size(size, size).radius(size * 0.5).fill(color)
}

/// 4 个小方块组成的「分屏」图标；中间的 2 号块用强调色点亮。
pub fn snap_glyph(p: &Palette, size: f32) -> El {
    let gap = size * 0.08;
    let cell = (size - gap) * 0.5;
    let mut icon = el().size(size, size);
    let (a, b, c, d) = if size >= 14.0 {
        (alpha(p.accent, 0.95), alpha(p.accent, 0.45), alpha(p.text, 0.55), alpha(p.text, 0.35))
    } else {
        (p.accent, alpha(p.accent, 0.5), alpha(p.text, 0.55), alpha(p.text, 0.35))
    };
    icon = icon
        .child(el().absolute(0.0, 0.0).size(cell, cell).radius(cell * 0.22).fill(b))
        .child(el().absolute(cell + gap, 0.0).size(cell, cell).radius(cell * 0.22).fill(a))
        .child(el().absolute(0.0, cell + gap).size(cell, cell).radius(cell * 0.22).fill(c))
        .child(el().absolute(cell + gap, cell + gap).size(cell, cell).radius(cell * 0.22).fill(d));
    icon
}

pub fn secondary_button(key: &str, label: &str, p: &Palette) -> El {
    row().key(key).role("button").label(label).focusable(true).h(36.0).px(12.0).radius(9.0).center_y().gap(6.0)
        .fill(p.card).border(1.0, p.border_strong).hover_fill(p.card_hover).cursor(Cursor::Pointer)
        .child(text(label).font(font(12.5, 620.0)).color(p.text))
}

pub fn danger_button(key: &str, label: &str, disabled: bool, p: &Palette) -> El {
    let mut b = row().key(key).role("button").label(label).focusable(!disabled).h(36.0).px(12.0).radius(9.0).center_y().gap(6.0);
    if disabled {
        b = b.fill(alpha(p.card, 0.4)).border(1.0, p.border).disabled(true)
            .child(text(label).font(font(12.5, 620.0)).color(p.text_faint));
    } else {
        b = b.fill(alpha(p.red, 0.10)).border(1.0, alpha(p.red, 0.30)).hover_fill(alpha(p.red, 0.20)).cursor(Cursor::Pointer)
            .child(text(label).font(font(12.5, 620.0)).color(p.red));
    }
    b
}

pub fn primary_button(key: &str, label: &str, p: &Palette) -> El {
    row().key(key).role("button").label(label).focusable(true).h(36.0).px(14.0).radius(9.0).center_y().gap(7.0)
        .fill(p.accent).hover_fill(white(0.92)).cursor(Cursor::Pointer)
        .child(text(label).font(font(12.5, 720.0)).color(p.on_accent))
}

pub fn ghost_button(key: &str, label: &str, p: &Palette) -> El {
    row().key(key).role("button").label(label).focusable(true).h(36.0).px(10.0).radius(9.0).center_y()
        .fill(alpha(p.text, 0.0)).hover_fill(alpha(p.text, 0.07)).cursor(Cursor::Pointer)
        .child(text(label).font(font(12.5, 600.0)).color(p.text_dim))
}

/// 快捷键键帽，例如 ⌃⌥S。
pub fn keycap(label: &str, p: &Palette) -> El {
    row().key("hotkey-keycap").h(30.0).px(10.0).radius(8.0).center().fill(p.panel).border(1.0, p.border_strong)
        .child(text(label).font(font(13.0, 680.0)).color(p.text))
}

pub fn percent_text(z: &crate::model::Zone) -> String {
    format!("宽 {:.0}% · 高 {:.0}%", z.w * 100.0, z.h * 100.0)
}
