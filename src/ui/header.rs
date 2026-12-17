//! 主区顶部：无边框的大标题、一句状态说明，右侧只留全屏编辑。
//! 分屏启用/暂停统一由顶部系统栏菜单控制，主窗口不再重复放开关。

use rune::{Align, Cursor, El, col, el, row, text, text_input};

use crate::i18n::{Key, tr};
use crate::model::hotkey_label;
use crate::state::State;
use crate::ui::theme::{Palette, font, srgb, white};
use crate::ui::widgets::{dot, keycap};

pub fn header(s: &State, p: &Palette) -> El {
    let hk = hotkey_label(&s.config.hotkey);
    let name_field = text_input(&s.name_edit, font(27.0, 700.0))
        .key("layout-name").label(tr(s.lang, Key::LayoutName)).w(300.0).h(42.0).px(2.0).radius(8.0)
        .fill(white(0.0)).border(1.0, white(0.0)).focus_border(white(0.0)).color(p.text).align_y(Align::Center)
        .placeholder(tr(s.lang, Key::LayoutName), p.text_faint)
        .on_edit(|s: &mut State| &mut s.name_edit)
        .on_input_change(|s: &mut State, _| s.rename_layout());

    let desktop_edit = row().key("desktop-edit").role("button").label(tr(s.lang, Key::EditOnDesktopLabel)).focusable(true)
        .h(34.0).px(15.0).radius(9.0).center().gap(7.0)
        .fill(p.accent).hover_fill(srgb(146, 172, 255)).cursor(Cursor::Pointer)
        .on_press(|s: &mut State| s.edit_on_desktop())
        .child(text(tr(s.lang, Key::EditOnDesktop)).font(font(12.5, 660.0)).color(p.on_accent));

    let title_row = row().w_full().gap(8.0).center_y()
        .child(name_field).child(el().grow(1.0))
        .child(desktop_edit);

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
        return line(p.amber, srgb(232, 190, 132), tr(s.lang, Key::PausedHint).into());
    }
    row().key("subtitle").w_full().h(24.0).gap(8.0).center_y()
        .child(keycap(hk, p))
        .child(text(tr(s.lang, Key::DragHint)).font(font(12.5, 500.0)).color(p.text_dim))
}

