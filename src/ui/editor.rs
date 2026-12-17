//! 主区中部：画布上的假桌面、可拖动/缩放的区域卡片、工具栏与底部状态行。

use rune::{Cursor, El, col, el, row, text};

use crate::model::{Zone, hotkey_label};
use crate::state::{CANVAS_H, CANVAS_W, MENU_H, SCREEN_H, SCREEN_W, SCREEN_X, SCREEN_Y, State, WORK_H, WORK_W};
use crate::ui::theme::{Palette, alpha, font, rgb, white};
use crate::ui::widgets::{danger_button, dot, percent_text, secondary_button};

pub fn editor_card(s: &State, p: &Palette) -> El {
    col().key("editor-card").w_full().radius(18.0).fill(p.panel).border(1.0, p.border).padding(14.0)
        .child(row().w_full().center().child(canvas(s, p)))
}

fn canvas(s: &State, p: &Palette) -> El {
    let screen = el().key("screen").absolute(SCREEN_X, SCREEN_Y).size(SCREEN_W, SCREEN_H).radius(12.0)
        .gradient(rgb(26, 37, 58), rgb(8, 12, 20)).border(1.0, white(0.10)).clip_rounded(12.0)
        .child(el().absolute(430.0, 120.0).size(300.0, 300.0).radius(150.0).fill(alpha(p.accent, 0.055)))
        .child(el().absolute(-70.0, 250.0).size(260.0, 260.0).radius(130.0).fill(alpha(rgb(125, 110, 255), 0.05)))
        .child(menu_bar(p));

    let zones = &s.config.active_layout().zones;
    let mut screen = screen;
    for (i, z) in zones.iter().enumerate() {
        screen = screen.child(zone_card(i, *z, i == s.selected_zone, p));
    }
    el().key("canvas").size(CANVAS_W, CANVAS_H).child(screen)
}

/// 假菜单栏：左边几个小圆点和短条模拟菜单，右边模拟状态图标。
fn menu_bar(p: &Palette) -> El {
    let bar = |w: f32, c: rune::Color| el().w(w).h(3.0).radius(1.5).fill(c);
    row().key("fake-menubar").absolute(0.0, 0.0).w_full().h(MENU_H).px(10.0).center_y().gap(5.0)
        .fill(rgb(7, 10, 16))
        .child(el().size(5.0, 5.0).radius(2.5).fill(white(0.52)))
        .child(bar(13.0, white(0.26))).child(bar(9.0, white(0.20))).child(bar(11.0, white(0.20))).child(bar(7.0, white(0.16)))
        .child(el().grow(1.0))
        .child(bar(9.0, white(0.22))).child(bar(12.0, white(0.16)))
        .child(el().size(5.0, 5.0).radius(2.5).fill(alpha(p.accent, 0.85)))
}

fn zone_card(idx: usize, z: Zone, selected: bool, p: &Palette) -> El {
    let zx = z.x * WORK_W;
    let zy = MENU_H + z.y * WORK_H;
    let zw = z.w * WORK_W;
    let zh = z.h * WORK_H;
    let pad = 3.0;
    let (x, y, w, h) = (zx + pad, zy + pad, (zw - pad * 2.0).max(3.0), (zh - pad * 2.0).max(3.0));

    let fill = if selected { alpha(p.accent, 0.30) } else { white(0.055) };
    let hover = if selected { alpha(p.accent, 0.40) } else { white(0.09) };
    let border = if selected { p.accent } else { white(0.16) };
    let border_w = if selected { 2.0 } else { 1.0 };
    let radius = 10.0;
    let mut card = col().key(format!("canvas-zone-{idx}")).role("button").label(format!("区域 {}，{}", idx + 1, percent_text(&z)))
        .absolute(x, y).size(w, h).radius(radius).fill(fill).border(border_w, border).hover_fill(hover)
        .cursor(Cursor::Grab).on_drag(move |s: &mut State, d: &mut rune::Drag, _| s.move_drag(idx, d));

    if w < 84.0 || h < 44.0 {
        return card;
    }
    let compact = w < 170.0 || h < 82.0;
    let chip = if compact { 20.0 } else { 24.0 };
    let chip_bg = if selected { white(0.95) } else { white(0.11) };
    let chip_fg = if selected { p.on_accent } else { white(0.86) };
    let number = row().size(chip, chip).radius(chip * 0.28).center().fill(chip_bg)
        .child(text((idx + 1).to_string()).font(font(if compact { 11.0 } else { 12.5 }, 760.0)).color(chip_fg));

    let mut top = row().w_full().center_y().gap(7.0).px(if compact { 7.0 } else { 10.0 }).pt(if compact { 6.0 } else { 8.0 }).child(number);
    let show_name = w >= 118.0;
    if show_name {
        top = top.child(text(format!("区域 {}", idx + 1)).font(font(if compact { 12.0 } else { 13.5 }, 680.0))
            .color(if selected { p.text } else { rgb(222, 229, 240) }));
    }
    if w >= 235.0 && h >= 44.0 {
        top = top.child(el().grow(1.0)).child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0))
            .font(font(11.0, 620.0)).color(if selected { white(0.82) } else { p.text_faint }));
    }
    card = card.child(top);

    if !compact && h >= 96.0 && show_name {
        let detail = if selected { "拖动移动 · 拖右下角缩放" } else { "点击选中" };
        card = card.child(col().px(10.0).pt(6.0).gap(3.0)
            .child(text(percent_text(&z)).font(font(11.5, 520.0)).color(if selected { white(0.80) } else { p.text_dim }))
            .child(text(detail).font(font(11.0, 500.0)).color(if selected { white(0.62) } else { p.text_faint })));
    } else if compact && h >= 54.0 && show_name && w >= 140.0 {
        card = card.child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0)).font(font(11.0, 560.0))
            .color(if selected { white(0.78) } else { p.text_dim }).px(10.0).pt(3.0));
    }

    if selected {
        let handle = el().key(format!("zone-resize-{idx}")).absolute((w - 19.0).max(0.0), (h - 19.0).max(0.0))
            .size(14.0, 14.0).radius(4.0).fill(p.accent).border(1.5, white(0.85)).cursor(Cursor::ResizeNwse)
            .on_drag(move |s: &mut State, d: &mut rune::Drag, _| s.resize_drag(idx, d));
        card = card.child(handle);
    }
    card
}

pub fn toolbar(s: &State, p: &Palette) -> El {
    let zones = s.active_zones();
    let idx = s.selected_zone.min(zones.len().saturating_sub(1));
    let z = zones.get(idx).copied().unwrap_or(Zone { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
    let info = col().gap(2.0)
        .child(row().gap(8.0).center_y()
            .child(text(format!("已选 区域 {}", idx + 1)).font(font(13.5, 680.0)).color(p.text))
            .child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0)).font(font(11.5, 620.0)).color(rgb(150, 196, 250))))
        .child(text(format!("x {:.0}% · y {:.0}% · 宽 {:.0}% · 高 {:.0}%", z.x * 100.0, z.y * 100.0, z.w * 100.0, z.h * 100.0))
            .font(font(11.0, 500.0)).color(p.text_faint));

    let can_delete = zones.len() > 1;
    let buttons = row().gap(8.0).center_y()
        .child(secondary_button("split-vertical", "左右拆分", p).on_press(|s: &mut State| s.split_selected(crate::model::Axis::Vertical)))
        .child(secondary_button("split-horizontal", "上下拆分", p).on_press(|s: &mut State| s.split_selected(crate::model::Axis::Horizontal)))
        .child(secondary_button("add-zone", "添加区域", p).on_press(|s: &mut State| s.add_zone()))
        .child(danger_button("remove-zone", "删除区域", !can_delete, p).on_press(|s: &mut State| s.remove_selected()));

    row().key("toolbar").w_full().gap(12.0).center_y().child(info).child(el().grow(1.0)).child(buttons)
}

pub fn status_row(s: &State, p: &Palette) -> El {
    let hk = hotkey_label(&s.config.hotkey);
    let (color, message, msg_color) = if let Some(notice) = &s.notice {
        (p.amber, notice.clone(), p.amber)
    } else if !s.status.message.is_empty() {
        (if s.status.ok { p.green } else { p.red }, s.status.message.clone(), if s.status.ok { rgb(182, 226, 204) } else { rgb(255, 156, 156) })
    } else if !s.config.enabled {
        (p.amber, format!("分屏已暂停：打开右上角「启用」开关后，按住 {hk} 才会显示叠加层。"), p.text_dim)
    } else {
        (p.accent, format!("提示：拖动任意窗口时按住 {hk} 显示当前策略，拖入高亮区域后松开鼠标即可吸附。"), p.text_dim)
    };
    let right_hint = if s.permission_trusted { "可先点「预览叠加层」查看桌面效果" } else { "授权后即可拖动其他 App 的窗口" };
    row().key("status-row").w_full().gap(8.0).center_y()
        .child(dot(color, 7.0))
        .child(text(message).font(font(12.5, 540.0)).color(msg_color).max_lines(2))
        .child(el().grow(1.0))
        .child(text(right_hint).font(font(11.5, 500.0)).color(p.text_faint))
}
