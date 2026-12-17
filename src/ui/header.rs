//! 主区顶部：无边框的大标题、一句状态说明，右侧只留删除、全屏编辑和启用开关。

use rune::tok::motion;
use rune::{Align, Cursor, El, col, el, row, text, text_input};

use crate::model::hotkey_label;
use crate::state::State;
use crate::ui::theme::{Palette, alpha, font, srgb, white};
use crate::ui::widgets::{dot, keycap};

pub fn header(s: &State, p: &Palette) -> El {
    let hk = hotkey_label(&s.config.hotkey);
    let name_field = text_input(&s.name_edit, font(27.0, 700.0))
        .key("layout-name").label("策略名称").w(300.0).h(42.0).px(2.0).radius(8.0)
        .fill(white(0.0)).border(1.0, white(0.0)).focus_border(white(0.0)).color(p.text).align_y(Align::Center)
        .placeholder("策略名称", p.text_faint)
        .on_edit(|s: &mut State| &mut s.name_edit)
        .on_input_change(|s: &mut State, _| s.rename_layout());

    let can_delete = s.config.layouts.len() > 1;
    let mut delete = row().key("delete-layout").role("button").label("删除当前策略").focusable(can_delete)
        .h(34.0).px(9.0).radius(8.0).center().fill(white(0.0));
    if can_delete {
        delete = delete.hover_fill(srgb(37, 26, 29)).cursor(Cursor::Pointer)
            .on_press(|s: &mut State| s.delete_layout())
            .child(text("删除").font(font(12.0, 500.0)).color(p.text_faint));
    } else {
        delete = delete.disabled(true).child(text("删除").font(font(12.0, 500.0)).color(srgb(56, 59, 68)));
    }

    let desktop_edit = row().key("desktop-edit").role("button").label("在桌面上全屏编辑策略").focusable(true)
        .h(34.0).px(15.0).radius(9.0).center().gap(7.0)
        .fill(p.accent).hover_fill(srgb(146, 172, 255)).cursor(Cursor::Pointer)
        .on_press(|s: &mut State| s.edit_on_desktop())
        .child(text("全屏编辑").font(font(12.5, 660.0)).color(p.on_accent));

    let enable = enable_control(s.config.enabled, p);
    let title_row = row().w_full().gap(8.0).center_y()
        .child(name_field).child(el().grow(1.0))
        .child(delete).child(desktop_edit).child(el().w(4.0)).child(enable);

    let sub_row = subtitle_row(s, &hk, p);
    col().key("header").w_full().gap(8.0).child(title_row).child(sub_row)
}

/// 副标题同时承担状态行：默认是快捷键提示，有结果/暂停/权限问题时只显示那一条。
fn subtitle_row(s: &State, hk: &str, p: &Palette) -> El {
    let line = |c: rune::Color, tc: rune::Color, msg: String| {
        row().key("subtitle").w_full().h(24.0).gap(8.0).center_y()
            .child(dot(c, 6.0))
            .child(text(msg).font(font(12.5, 500.0)).color(tc).max_lines(1))
    };
    if let Some(notice) = &s.notice {
        return line(p.amber, p.amber, notice.clone());
    }
    if !s.status.message.is_empty() {
        let (c, tc) = if s.status.ok { (p.green, srgb(164, 226, 194)) } else { (p.red, srgb(255, 154, 154)) };
        return line(c, tc, s.status.message.clone());
    }
    if !s.config.enabled {
        return line(p.amber, srgb(232, 190, 132), "分屏已暂停，打开右上角开关即可恢复".into());
    }
    row().key("subtitle").w_full().h(24.0).gap(8.0).center_y()
        .child(keycap(hk, p))
        .child(text("按住并拖动窗口，移入区域松开即可吸附").font(font(12.5, 500.0)).color(p.text_dim))
}

fn enable_control(on: bool, p: &Palette) -> El {
    let knob = el().key("enable-knob").size(17.0, 17.0).radius(8.5).fill(srgb(255, 255, 255))
        .absolute(if on { 20.0 } else { 3.0 }, 3.0);
    el().key("enable-switch").role("switch").label("启用分屏").checked(on).focusable(true)
        .size(40.0, 23.0).radius(11.5)
        .fill(if on { p.accent } else { srgb(48, 51, 60) })
        .border(1.0, if on { alpha(white(1.0), 0.10) } else { white(0.03) })
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.toggle_enabled())
        .child(knob)
}
