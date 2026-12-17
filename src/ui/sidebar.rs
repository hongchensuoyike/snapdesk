//! 左侧栏：安静的策略列表 + 底部一行权限状态。没有副标题、计数和装饰卡片。

use rune::{Cursor, El, PopupMenu, ScrollSpec, Tx, col, el, row, text};

use crate::i18n::{ALL_LANGS, Key, Lang, tf, tr};
use crate::model::{Layout, display_name};
use crate::state::State;
use crate::ui::theme::{Palette, alpha, font, srgb, white};
use crate::ui::widgets::{dot, primary_button, secondary_button};

const ITEM_H: f32 = 40.0;

pub fn sidebar(s: &State, p: &Palette) -> El {
    let can_delete = s.config.layouts.len() > 1;
    let items: Vec<El> = s.config.layouts.iter().enumerate()
        .map(|(i, layout)| layout_item(i, layout, s.config.active == layout.id, can_delete, s.lang, p))
        .collect();
    let list = col().w_full().gap(3.0).children(items);
    let list_scroll = el().key("layout-list").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(list);

    let new_btn = row().key("new-layout").role("button").label(tr(s.lang, Key::NewLayout)).focusable(true)
        .size(26.0, 26.0).center().radius(7.0).fill(white(0.0)).hover_fill(white(0.04)).cursor(Cursor::Pointer)
        .on_press(|s: &mut State| s.new_layout_on_desktop())
        .child(text("+").font(font(18.0, 440.0)).color(p.text_dim));

    let language_button = row().key("language-picker").role("button").label(tr(s.lang, Key::LanguageLabel))
        .focusable(true).h(24.0).px(7.0).radius(6.0).center_y().gap(4.0)
        .fill(white(0.0)).hover_fill(white(0.04)).cursor(Cursor::Pointer)
        .on_press(|s: &mut State, tx: &mut Tx| {
            let mut options: Vec<(&str, String)> = vec![("auto", tr(s.lang, Key::LanguageSystem).into())];
            options.extend(ALL_LANGS.iter().map(|l| (l.id(), l.native_name().to_string())));
            let selected = s.config.language.clone();
            tx.popup_menu(PopupMenu::picker(options, &selected), "language-picker", |s: &mut State, picked, _| {
                if let Some(id) = picked { s.set_language(id); }
            });
        })
        .child(text(s.lang.native_name()).font(font(11.0, 540.0)).color(p.text_faint).max_lines(1));

    let brand = row().w_full().center_y().gap(4.0)
        .child(text("SnapDesk").font(font(16.0, 700.0)).color(p.text))
        .child(el().grow(1.0))
        .child(language_button);

    let section = row().w_full().center_y().gap(8.0)
        .child(el().pl(2.0).child(text(tr(s.lang, Key::Layouts)).font(font(11.5, 560.0)).color(p.text_faint)))
        .child(el().grow(1.0))
        .child(new_btn);

    // 顶部留出 macOS 红黄绿交通灯按钮的位置，避免标题被遮挡。
    col().key("sidebar").w(232.0).h_full().fill(p.sidebar).border_sides([0.0, 1.0, 0.0, 0.0], p.border)
        .child(col().w_full().h_full().px(14.0).pt(48.0).pb(16.0)
            .child(brand)
            .child(el().h(22.0))
            .child(section)
            .child(el().h(10.0))
            .child(list_scroll)
            .child(el().h(12.0))
            .child(permission_status(s, p)))
}

fn layout_item(idx: usize, layout: &Layout, selected: bool, can_delete: bool, lang: Lang, p: &Palette) -> El {
    let fill = if selected { srgb(29, 31, 38) } else { srgb(17, 18, 22) };
    let hover = if selected { srgb(33, 35, 43) } else { srgb(23, 25, 31) };
    let name_color = if selected { p.text } else { srgb(176, 180, 193) };
    let name = display_name(layout, lang);
    let count = layout.zones.len().to_string();
    let mut item = row().key(format!("layout-item-{idx}")).role("button").label(tf(lang, Key::LayoutItemLabel, &[&name, &count]))
        .focusable(true).w_full().h(ITEM_H).pl(9.0).pr(0.0).gap(10.0).center_y().radius(9.0)
        .fill(fill).hover_fill(hover).cursor(Cursor::Pointer)
        .on_press(move |s: &mut State| s.select_layout(idx))
        .child(thumb(layout, selected, p))
        .child(text(&name).font(font(13.0, if selected { 640.0 } else { 520.0 })).color(name_color).max_lines(1))
        .child(el().grow(1.0));
    if selected {
        item = item.child(delete_button(idx, can_delete, lang, p));
    }
    item
}

/// 当前策略行右侧的减号，与上方「新建策略」的加号同列对齐。
fn delete_button(idx: usize, can_delete: bool, lang: Lang, p: &Palette) -> El {
    let mut btn = row().key(format!("delete-layout-{idx}")).role("button").label(tr(lang, Key::DeleteLayout)).focusable(can_delete)
        .size(26.0, 26.0).center().radius(7.0).fill(white(0.0));
    if can_delete {
        btn = btn.hover_fill(srgb(37, 26, 29)).cursor(Cursor::Pointer)
            .on_press(move |s: &mut State| s.delete_layout())
            .child(text("−").font(font(18.0, 440.0)).color(p.text_dim));
    } else {
        btn = btn.disabled(true).child(text("−").font(font(18.0, 440.0)).color(srgb(56, 59, 68)));
    }
    btn
}

/// 30×20 的迷你屏幕：只画区域块，不加假菜单栏、不加文字。
fn thumb(layout: &Layout, selected: bool, p: &Palette) -> El {
    let (w, h) = (30.0_f32, 20.0_f32);
    let color = if selected { p.accent } else { srgb(88, 93, 108) };
    let mut t = el().key("thumb").size(w, h).radius(4.0)
        .fill(if selected { srgb(17, 19, 25) } else { srgb(24, 26, 32) })
        .border(1.0, if selected { alpha(p.accent, 0.30) } else { white(0.025) }).clip_rounded(4.0);
    for z in &layout.zones {
        let zx = z.x * w;
        let zy = z.y * h;
        let zw = (z.w * w).max(1.5);
        let zh = (z.h * h).max(1.5);
        t = t.child(el().absolute(zx + 0.75, zy + 0.75).size((zw - 1.5).max(1.0), (zh - 1.5).max(1.0)).radius(1.5).fill(color));
    }
    t
}

fn permission_status(s: &State, p: &Palette) -> El {
    if s.permission_trusted {
        let recheck = row().key("recheck-permission").role("button").label(tr(s.lang, Key::RecheckPermissionLabel)).focusable(true)
            .h(24.0).px(7.0).radius(6.0).center().fill(white(0.0)).hover_fill(white(0.035)).cursor(Cursor::Pointer)
            .on_press(|s: &mut State| s.refresh_permission())
            .child(text(tr(s.lang, Key::Recheck)).font(font(11.0, 500.0)).color(p.text_faint));
        return col().key("permission-ok").w_full().gap(3.0)
            .child(row().w_full().gap(8.0).pl(2.0).center_y()
                .child(dot(p.green, 6.0))
                .child(text(tr(s.lang, Key::PermissionOn)).font(font(11.5, 500.0)).color(p.text_faint).grow(1.0).min_w(0.0).wrap()))
            .child(row().w_full().child(el().grow(1.0)).child(recheck));
    }
    let grant = primary_button("grant-permission", tr(s.lang, Key::Grant), p).h(32.0).on_press(|s: &mut State| s.request_permission());
    let recheck = secondary_button("recheck-permission", tr(s.lang, Key::Recheck), p).h(32.0).on_press(|s: &mut State| s.refresh_permission());
    col().key("permission-needed").w_full().radius(12.0).padding(12.0).gap(8.0)
        .fill(srgb(29, 26, 21)).border(1.0, alpha(p.amber, 0.20))
        .child(row().w_full().gap(7.0).center_y().child(dot(p.amber, 6.0))
            .child(text(tr(s.lang, Key::NeedPermission)).font(font(11.5, 620.0)).color(p.amber).grow(1.0).min_w(0.0).wrap()))
        .child(text(tr(s.lang, Key::PermissionBody)).font(font(11.5, 480.0)).color(p.text_dim).wrap())
        .child(row().w_full().gap(6.0).child(grant).child(recheck))
}
