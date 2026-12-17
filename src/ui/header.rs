//! 主区顶部：当前策略标题（可编辑）、区域摘要与结果/暂停状态行。
//! 分屏启用/暂停统一由顶部系统栏菜单控制，主窗口不再重复放开关，也不重复画区域预览。

use rune::{Align, El, col, el, row, text, text_input};

use crate::i18n::{Key, tf, tr};
use crate::model::Zone;
use crate::state::State;
use crate::ui::theme::{Palette, font, srgb, white};
use crate::ui::widgets::dot;

pub fn header(s: &State, p: &Palette) -> El {
    let name_field = text_input(&s.name_edit, font(30.0, 700.0))
        .key("layout-name").label(tr(s.lang, Key::LayoutName)).w(420.0).h(44.0).px(2.0).radius(8.0)
        .fill(white(0.0)).border(1.0, white(0.0)).focus_border(white(0.0)).color(p.text).align_y(Align::Center)
        .placeholder(tr(s.lang, Key::LayoutName), p.text_faint)
        .on_edit(|s: &mut State| &mut s.name_edit)
        .on_input_change(|s: &mut State, _| s.rename_layout());

    let caption = text(tr(s.lang, Key::CurrentLayout)).key("current-layout-caption")
        .font(font(11.5, 600.0)).color(p.text_faint);
    let summary = text(zone_summary(&s.config.active_layout().zones, s.lang)).key("layout-summary")
        .font(font(12.5, 500.0)).color(p.text_dim).max_lines(1);

    let mut head = col().key("header").w_full()
        .child(caption)
        .child(el().h(8.0))
        .child(row().w_full().h(44.0).center_y().child(name_field))
        .child(el().h(2.0))
        .child(summary);

    if let Some((dot_color, text_color, msg)) = status_line(s, p) {
        head = head.child(el().h(8.0)).child(
            row().key("status-line").w_full().h(22.0).gap(8.0).center_y()
                .child(dot(dot_color, 6.0))
                .child(text(msg).font(font(12.5, 500.0)).color(text_color).max_lines(1))
        );
    }
    head
}

/// 状态行：有本地提示/吸附结果/暂停时显示一条，否则不占位。
fn status_line(s: &State, p: &Palette) -> Option<(rune::Color, rune::Color, String)> {
    if let Some(notice) = &s.notice {
        return Some((p.amber, p.amber, notice.clone()));
    }
    if !s.status.message.is_empty() {
        let (c, tc) = if s.status.ok { (p.green, srgb(164, 226, 194)) } else { (p.red, srgb(255, 154, 154)) };
        return Some((c, tc, s.status.message.clone()));
    }
    if !s.config.enabled {
        return Some((p.amber, srgb(232, 190, 132), tr(s.lang, Key::PausedHint).into()));
    }
    None
}

/// 区域摘要：区域数 + 规则并排时列出各列宽度（或上下排列时列出各行高度）。
fn zone_summary(zones: &[Zone], lang: crate::i18n::Lang) -> String {
    let count = tf(lang, Key::ZoneCount, &[&zones.len().to_string()]);
    let side_by_side = zones.len() > 1 && zones.iter().all(|z| z.y.abs() < 0.001 && (z.h - 1.0).abs() < 0.001);
    let stacked = zones.len() > 1 && zones.iter().all(|z| z.x.abs() < 0.001 && (z.w - 1.0).abs() < 0.001);
    if side_by_side {
        let parts: Vec<String> = zones.iter().map(|z| format!("{:.0}%", z.w * 100.0)).collect();
        format!("{count} · {}", parts.join(" / "))
    } else if stacked {
        let parts: Vec<String> = zones.iter().map(|z| format!("{:.0}%", z.h * 100.0)).collect();
        format!("{count} · {}", parts.join(" / "))
    } else {
        count
    }
}
