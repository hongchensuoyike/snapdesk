//! 主区中部：当前策略的只读预览卡片与底部状态行。
//! 主窗口不提供画布编辑；所有区域调整都在桌面全屏蒙版编辑器（edit_overlay）里完成。

use rune::{Color, El, col, el, row, text};

use crate::model::{Zone, hotkey_label};
use crate::state::State;
use crate::ui::theme::{Palette, alpha, font, rgb, white};
use crate::ui::widgets::{dot, percent_text};

// 预览画布几何（点）。屏幕四周留 12 pt 边距，顶部 14 pt 是假菜单栏，区域只排在工作区里。
const CANVAS_W: f32 = 720.0;
const CANVAS_H: f32 = 450.0;
const SCREEN_X: f32 = 12.0;
const SCREEN_Y: f32 = 12.0;
const MENU_H: f32 = 14.0;
const SCREEN_W: f32 = CANVAS_W - SCREEN_X * 2.0;
const SCREEN_H: f32 = CANVAS_H - SCREEN_Y * 2.0;
const WORK_W: f32 = SCREEN_W;
const WORK_H: f32 = SCREEN_H - MENU_H;

pub fn editor_card(s: &State, p: &Palette) -> El {
    let zones = s.config.active_layout().zones.clone();
    let header = row().w_full().center_y().gap(8.0)
        .child(text("策略预览").font(font(13.5, 700.0)).color(p.text))
        .child(text(format!("{} 个区域", zones.len())).font(font(11.5, 600.0)).color(p.text_faint))
        .child(el().grow(1.0))
        .child(text("只读 · 点右上角「全屏编辑」在桌面蒙版上修改").font(font(11.5, 500.0)).color(p.text_faint));
    let hint = row().w_full().center_y().gap(8.0)
        .child(dot(p.accent, 6.0))
        .child(text("桌面全屏编辑：移动鼠标出分割线，单击分割，按住 Shift 切横线；拖动框选多个区域，松开自动合并。")
            .font(font(11.5, 520.0)).color(p.text_dim));
    col().key("editor-card").w_full().radius(18.0).fill(p.panel).border(1.0, p.border).padding(16.0).gap(12.0)
        .child(header)
        .child(row().w_full().center().child(canvas(&zones, p)))
        .child(hint)
}

fn canvas(zones: &[Zone], p: &Palette) -> El {
    let screen = el().key("screen").absolute(SCREEN_X, SCREEN_Y).size(SCREEN_W, SCREEN_H).radius(12.0)
        .gradient(rgb(26, 37, 58), rgb(8, 12, 20)).border(1.0, white(0.10)).clip_rounded(12.0)
        .child(el().absolute(430.0, 120.0).size(300.0, 300.0).radius(150.0).fill(alpha(p.accent, 0.055)))
        .child(el().absolute(-70.0, 250.0).size(260.0, 260.0).radius(130.0).fill(alpha(rgb(125, 110, 255), 0.05)))
        .child(menu_bar(p));

    let mut screen = screen;
    for (i, z) in zones.iter().enumerate() {
        screen = screen.child(zone_preview(i, *z, p));
    }
    el().key("canvas").size(CANVAS_W, CANVAS_H).child(screen)
}

/// 假菜单栏：左边几个小圆点和短条模拟菜单，右边模拟状态图标。
fn menu_bar(p: &Palette) -> El {
    let bar = |w: f32, c: Color| el().w(w).h(3.0).radius(1.5).fill(c);
    row().key("fake-menubar").absolute(0.0, 0.0).w_full().h(MENU_H).px(10.0).center_y().gap(5.0)
        .fill(rgb(7, 10, 16))
        .child(el().size(5.0, 5.0).radius(2.5).fill(white(0.52)))
        .child(bar(13.0, white(0.26))).child(bar(9.0, white(0.20))).child(bar(11.0, white(0.20))).child(bar(7.0, white(0.16)))
        .child(el().grow(1.0))
        .child(bar(9.0, white(0.22))).child(bar(12.0, white(0.16)))
        .child(el().size(5.0, 5.0).radius(2.5).fill(alpha(p.accent, 0.85)))
}

/// 只读的区域示意块：没有任何点击/拖拽/悬停交互。
fn zone_preview(idx: usize, z: Zone, p: &Palette) -> El {
    let zx = z.x * WORK_W;
    let zy = MENU_H + z.y * WORK_H;
    let zw = z.w * WORK_W;
    let zh = z.h * WORK_H;
    let pad = 3.0;
    let (x, y, w, h) = (zx + pad, zy + pad, (zw - pad * 2.0).max(3.0), (zh - pad * 2.0).max(3.0));

    let mut card = col().key(format!("canvas-zone-{idx}")).label(format!("区域 {}，{}", idx + 1, percent_text(&z)))
        .absolute(x, y).size(w, h).radius(10.0).fill(white(0.055)).border(1.0, white(0.16)).clip_rounded(10.0);
    if w < 84.0 || h < 44.0 { return card; }

    let compact = w < 170.0 || h < 82.0;
    let chip = if compact { 20.0 } else { 24.0 };
    let number = row().size(chip, chip).radius(chip * 0.28).center().fill(white(0.11))
        .child(text((idx + 1).to_string()).font(font(if compact { 11.0 } else { 12.5 }, 760.0)).color(white(0.86)));
    let mut top = row().w_full().center_y().gap(7.0).px(if compact { 7.0 } else { 10.0 }).pt(if compact { 6.0 } else { 8.0 }).child(number);
    let show_name = w >= 118.0;
    if show_name {
        top = top.child(text(format!("区域 {}", idx + 1)).font(font(if compact { 12.0 } else { 13.5 }, 680.0)).color(rgb(222, 229, 240)));
    }
    if w >= 235.0 && h >= 44.0 {
        top = top.child(el().grow(1.0)).child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0))
            .font(font(11.0, 620.0)).color(p.text_faint));
    }
    card = card.child(top);
    if !compact && h >= 92.0 && show_name {
        card = card.child(text(percent_text(&z)).font(font(11.5, 520.0)).color(p.text_dim).px(10.0).pt(6.0));
    } else if compact && h >= 54.0 && show_name && w >= 140.0 {
        card = card.child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0)).font(font(11.0, 560.0))
            .color(p.text_dim).px(10.0).pt(3.0));
    }
    card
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
    let right_hint = if s.permission_trusted { "可先点「全屏编辑」在桌面上直接分割" } else { "授权后即可拖动其他 App 的窗口" };
    row().key("status-row").w_full().gap(8.0).center_y()
        .child(dot(color, 7.0))
        .child(text(message).font(font(12.5, 540.0)).color(msg_color).max_lines(2))
        .child(el().grow(1.0))
        .child(text(right_hint).font(font(11.5, 500.0)).color(p.text_faint))
}
