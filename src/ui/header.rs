//! 主区顶部：可编辑的策略名称、当前使用徽标、说明文字、快捷键键帽、全屏编辑按钮与启用开关。

use rune::tok::motion;
use rune::{Align, Color, Cursor, El, col, el, row, text, text_input};

use crate::model::hotkey_label;
use crate::state::State;
use crate::ui::theme::{Palette, alpha, font, rgb, white};
use crate::ui::widgets::{dot, keycap, snap_glyph};

pub fn header(s: &State, p: &Palette) -> El {
    let hk = hotkey_label(&s.config.hotkey);
    let name_field = text_input(&s.name_edit, font(23.0, 730.0))
        .key("layout-name").label("策略名称").w(330.0).h(42.0).px(10.0).radius(10.0)
        .fill(p.field).border(1.0, p.border).focus_border(p.accent).color(p.text).align_y(Align::Center)
        .placeholder("策略名称", p.text_faint)
        .on_edit(|s: &mut State| &mut s.name_edit)
        .on_input_change(|s: &mut State, _| s.rename_layout());
    let badge = row().h(24.0).px(9.0).radius(12.0).center_y().gap(5.0)
        .fill(p.accent_soft).border(1.0, alpha(p.accent, 0.34))
        .child(dot(p.accent, 6.0))
        .child(text("当前使用").font(font(11.5, 660.0)).color(rgb(174, 213, 255)));

    let desktop_edit = row().key("desktop-edit").role("button").label("在桌面上全屏编辑策略").focusable(true)
        .h(36.0).px(12.0).radius(10.0).center_y().gap(7.0)
        .fill(alpha(p.accent, 0.14)).border(1.0, alpha(p.accent, 0.55)).hover_fill(alpha(p.accent, 0.24)).cursor(Cursor::Pointer)
        .on_press(|s: &mut State| s.edit_on_desktop())
        .child(snap_glyph(p, 15.0))
        .child(text("全屏编辑").font(font(12.5, 700.0)).color(rgb(188, 221, 255)));

    let enable = enable_control(s.config.enabled, p);
    let top_right = row().gap(10.0).center_y().child(keycap(&hk, p)).child(enable);
    let title_row = row().w_full().gap(10.0).center_y()
        .child(name_field).child(badge).child(el().grow(1.0)).child(top_right);

    let sub_text = if s.config.enabled {
        format!("拖动任意窗口时按住 {hk} 显示这套策略，拖入高亮区域后松开即可吸附。")
    } else {
        format!("分屏已暂停：打开右侧「启用」开关后，按住 {hk} 才会显示叠加层。")
    };
    let subtitle = text(sub_text).font(font(12.5, 500.0)).color(if s.config.enabled { p.text_dim } else { p.amber });
    let can_delete = s.config.layouts.len() > 1;
    let mut delete = row().key("delete-layout").role("button").label("删除当前策略").focusable(can_delete)
        .h(36.0).px(10.0).radius(10.0).center().gap(5.0);
    if can_delete {
        delete = delete.fill(alpha(p.red, 0.0)).hover_fill(alpha(p.red, 0.12)).cursor(Cursor::Pointer)
            .child(text("删除当前").font(font(12.0, 600.0)).color(p.text_dim))
            .on_press(|s: &mut State| s.delete_layout());
    } else {
        delete = delete.disabled(true).child(text("删除当前").font(font(12.0, 600.0)).color(p.text_faint));
    }
    let actions = row().gap(8.0).center_y().child(delete).child(desktop_edit);
    let sub_row = row().w_full().gap(12.0).center_y().child(subtitle).child(el().grow(1.0)).child(actions);

    col().key("header").w_full().gap(8.0).child(title_row).child(sub_row)
}

fn enable_control(on: bool, p: &Palette) -> El {
    let knob = el().key("enable-knob").size(18.0, 18.0).radius(9.0).fill(Color::WHITE)
        .absolute(if on { 21.0 } else { 3.0 }, 3.0);
    let track = el().key("enable-switch").role("switch").label("启用分屏").checked(on).focusable(true)
        .size(42.0, 24.0).radius(12.0)
        .fill(if on { p.accent } else { rgb(44, 53, 70) })
        .border(1.0, if on { alpha(white(1.0), 0.24) } else { p.border_strong })
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.toggle_enabled())
        .child(knob);
    let label = col().gap(1.0)
        .child(text("启用分屏").font(font(12.5, 680.0)).color(if on { p.text } else { p.text_dim }))
        .child(text(if on { "快捷键生效中" } else { "已暂停" }).font(font(11.0, 500.0)).color(if on { p.green } else { p.text_faint }));
    row().gap(9.0).center_y().child(track).child(label)
}
