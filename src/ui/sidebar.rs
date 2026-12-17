//! 左侧栏：品牌、策略列表、新建/复制/删除、辅助功能权限卡片。

use rune::{Cursor, El, ScrollSpec, col, el, row, text};

use crate::model::{Layout, Zone, hotkey_label};
use crate::state::State;
use crate::ui::theme::{Palette, alpha, font, rgb, white};
use crate::ui::widgets::{dot, primary_button, secondary_button, snap_glyph};

const ITEM_H: f32 = 56.0;

pub fn sidebar(s: &State, p: &Palette) -> El {
    let items: Vec<El> = s.config.layouts.iter().enumerate()
        .map(|(i, layout)| layout_item(i, layout, s.config.active == layout.id, p))
        .collect();
    let list = col().w_full().gap(8.0).children(items);
    let list_scroll = el().key("layout-list").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(list);

    let mut new_btn = row().key("new-layout").role("button").label("新建策略").focusable(true).w_full().h(42.0).center().gap(6.0)
        .radius(11.0).fill(alpha(p.accent, 0.07)).border(1.0, alpha(p.accent, 0.42)).border_dash(5.0, 4.0)
        .hover_fill(alpha(p.accent, 0.16)).cursor(Cursor::Pointer)
        .child(text("+  新建策略").font(font(13.0, 660.0)).color(rgb(168, 208, 255)));
    new_btn = new_btn.on_press(|s: &mut State| s.new_layout_on_desktop());

    let can_delete = s.config.layouts.len() > 1;
    let mut delete = row().key("delete-layout").role("button").label("删除当前策略").focusable(can_delete).h(34.0).px(10.0).radius(9.0).center().gap(5.0);
    if can_delete {
        delete = delete.fill(alpha(p.red, 0.0)).hover_fill(alpha(p.red, 0.12)).cursor(Cursor::Pointer)
            .child(text("删除当前").font(font(12.0, 600.0)).color(p.text_dim))
            .on_press(|s: &mut State| s.delete_layout());
    } else {
        delete = delete.disabled(true).child(text("删除当前").font(font(12.0, 600.0)).color(p.text_faint));
    }
    let dup = row().key("duplicate-layout").role("button").label("复制当前策略").focusable(true).h(34.0).px(10.0).radius(9.0).center().gap(5.0)
        .fill(alpha(p.text, 0.0)).hover_fill(alpha(p.text, 0.07)).cursor(Cursor::Pointer)
        .child(text("复制当前").font(font(12.0, 600.0)).color(p.text_dim))
        .on_press(|s: &mut State| s.duplicate_layout());
    let actions = row().w_full().gap(2.0).child(dup).child(delete).child(el().grow(1.0));

    let brand = row().w_full().gap(11.0).center_y()
        .child(el().size(36.0, 36.0).radius(11.0).gradient(rgb(82, 156, 255), rgb(38, 98, 220)).center().child(snap_glyph(&p, 20.0)))
        .child(col().gap(1.0)
            .child(text("SnapDesk").font(font(16.5, 760.0)).color(p.text))
            .child(text("自定义分屏策略").font(font(11.5, 500.0)).color(p.text_faint)))
        .child(el().grow(1.0));

    let section = row().w_full().gap(8.0).center_y()
        .child(text("分屏策略").font(font(12.0, 700.0)).color(p.text_dim))
        .child(el().grow(1.0))
        .child(el().h(20.0).px(7.0).radius(10.0).center().fill(white(0.06))
            .child(text(format!("{} 套", s.config.layouts.len())).font(font(11.0, 600.0)).color(p.text_faint)));

    // 顶部留出 macOS 红黄绿交通灯按钮的位置，避免品牌标题块被遮挡
    col().key("sidebar").w(268.0).h_full().fill(p.sidebar).border_sides([0.0, 1.0, 0.0, 0.0], p.border)
        .child(col().w_full().h_full().px(16.0).pt(30.0).pb(16.0).gap(12.0)
            .child(brand)
            .child(section)
            .child(list_scroll)
            .child(new_btn)
            .child(actions)
            .child(permission_card(s, p)))
}

fn layout_item(idx: usize, layout: &Layout, selected: bool, p: &Palette) -> El {
    let fill = if selected { p.accent_soft } else { white(0.0) };
    let border = if selected { alpha(p.accent, 0.50) } else { white(0.0) };
    let hover = if selected { p.accent_soft_strong } else { p.card };
    let name_color = if selected { p.text } else { rgb(214, 222, 235) };
    row().key(format!("layout-item-{idx}")).role("button").label(format!("{}，{} 个区域", layout.name, layout.zones.len()))
        .focusable(true).w_full().h(ITEM_H).px(10.0).gap(10.0).center_y().radius(12.0)
        .fill(fill).border(1.0, border).hover_fill(hover).cursor(Cursor::Pointer)
        .on_press(move |s: &mut State| s.select_layout(idx))
        .child(thumb(layout, selected, p))
        .child(col().grow(1.0).gap(2.0)
            .child(text(&layout.name).font(font(13.5, 660.0)).color(name_color).max_lines(1))
            .child(text(format!("{} 个区域", layout.zones.len())).font(font(11.0, 500.0)).color(p.text_faint)))
        .child(if selected { dot(p.accent, 7.0) } else { el().size(7.0, 7.0) })
}

/// 52×34 的迷你屏幕：顶部 4 pt 假菜单栏，其余是工作区里的区域块。
fn thumb(layout: &Layout, selected: bool, p: &Palette) -> El {
    let (w, h) = (52.0, 34.0);
    let (wx, wy, ww, wh) = (4.0_f32, 8.0_f32, w - 8.0, h - 12.0);
    let color = if selected { alpha(p.accent, 0.95) } else { alpha(p.text_dim, 0.62) };
    let mut t = el().key("thumb").size(w, h).radius(8.0).fill(if selected { rgb(8, 13, 22) } else { p.canvas_bg })
        .border(1.0, if selected { alpha(p.accent, 0.35) } else { p.border }).clip_rounded(8.0)
        .child(el().absolute(0.0, 0.0).size(w, 4.0).fill(white(0.06)));
    for z in &layout.zones {
        let zx = wx + z.x * ww;
        let zy = wy + z.y * wh;
        let zw = (z.w * ww).max(1.5);
        let zh = (z.h * wh).max(1.5);
        t = t.child(el().absolute(zx + 0.5, zy + 0.5).size((zw - 1.0).max(1.0), (zh - 1.0).max(1.0)).radius(2.0).fill(color));
    }
    t
}

fn permission_card(s: &State, p: &Palette) -> El {
    let hk = hotkey_label(&s.config.hotkey);
    if s.permission_trusted {
        let recheck = row().key("recheck-permission").role("button").label("重新检查辅助功能权限").focusable(true)
            .h(24.0).px(7.0).radius(7.0).center().fill(white(0.0)).hover_fill(white(0.08)).cursor(Cursor::Pointer)
            .on_press(|s: &mut State| s.refresh_permission())
            .child(text("重新检查").font(font(11.0, 600.0)).color(p.text_dim));
        return col().key("permission-ok").w_full().radius(12.0).padding(12.0).gap(7.0)
            .fill(alpha(p.green, 0.06)).border(1.0, alpha(p.green, 0.22))
            .child(row().w_full().gap(8.0).center_y()
                .child(dot(p.green, 8.0))
                .child(text("辅助功能已授权").font(font(12.5, 700.0)).color(p.text))
                .child(el().grow(1.0))
                .child(recheck))
            .child(text(format!("拖动窗口时按住 {hk} 显示当前策略，拖入高亮区域松开即可吸附。"))
                .font(font(11.5, 500.0)).color(p.text_dim).wrap());
    }
    let grant = primary_button("grant-permission", "去授权", p).on_press(|s: &mut State| s.request_permission());
    let recheck = secondary_button("recheck-permission", "重新检查", p).h(34.0).on_press(|s: &mut State| s.refresh_permission());
    col().key("permission-needed").w_full().radius(12.0).padding(12.0).gap(8.0)
        .fill(alpha(p.amber, 0.08)).border(1.0, alpha(p.amber, 0.32))
        .child(row().gap(8.0).center_y().child(dot(p.amber, 8.0)).child(text("需要辅助功能权限").font(font(12.5, 700.0)).color(p.amber)))
        .child(text("macOS 需要「辅助功能」权限，才允许 SnapDesk 移动其他 App 的窗口。")
            .font(font(11.5, 500.0)).color(p.text_dim).wrap())
        .child(row().w_full().gap(8.0).child(grant).child(recheck))
}

#[allow(dead_code)]
fn _zone_ty(_: Zone) {}
