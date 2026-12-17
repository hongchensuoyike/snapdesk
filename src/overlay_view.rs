//! 桌面上的分屏叠加层视图（每个屏幕一块透明 NSPanel，点击穿透）。
//! 只读 OverlayView 快照，不直接调用原生接口，方便独立预览与快照。

use std::sync::Arc;

use rune::{Color, Cx, El, Tx, col, el, row, text};

use crate::engine::Engine;
use crate::i18n::{Key, Lang, tf, tr};
use crate::model::{Zone, hotkey_label};
use crate::ui::theme::{Palette, alpha, font, rgb, white};

/// 叠加层一帧需要的全部数据（由 Engine 生成，实现了 PartialEq 用于判断是否需要重绘）。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct OverlayView {
    pub visible: bool,
    pub layout_name: String,
    /// 当前界面语言（决定卡片标题、操作提示和权限提示的文字）。
    pub lang: Lang,
    pub zones: Vec<Zone>,
    /// 叠加层本地可用工作区 [x, y, w, h]（点，不含菜单栏和 Dock）。
    pub work: [f32; 4],
    pub hovered: Option<usize>,
    /// Armed 待拖拽态：叠加层点击穿透保持显示，用很低的透明度只提示区域轮廓，
    /// 一旦检测到窗口真的在移动（转 Drag）就恢复普通高亮。
    pub armed: bool,
    /// 仅指针所在屏幕有提示文字。
    pub hint: String,
    pub warning: Option<String>,
    pub hotkey: String,
}

pub struct OverlayUiState {
    pub engine: Arc<Engine>,
    pub display: usize,
    pub view: OverlayView,
}

pub fn overlay_poll(s: &mut OverlayUiState, _t: f64, tx: &mut Tx) -> bool {
    let engine = s.engine.clone();
    engine.poll_overlay(s, tx)
}

pub fn overlay_view(s: &OverlayUiState, _cx: &mut Cx<OverlayUiState>) -> El {
    let root = el().key("overlay-root").w_full().h_full();
    let v = &s.view;
    if !v.visible || v.work[2] < 2.0 || v.work[3] < 2.0 { return root; }
    let p = Palette::dark();
    let [wx, wy, ww, wh] = v.work;

    let scrim_alpha = if v.armed { 0.12 } else { 0.44 };
    let scrim = el().key("scrim").absolute(wx, wy).size(ww, wh).fill(alpha(p.overlay_scrim, scrim_alpha));

    let mut children: Vec<El> = Vec::with_capacity(v.zones.len() + 4);
    for (i, zone) in v.zones.iter().enumerate() {
        children.push(zone_card(v, i, *zone, &p));
    }
    children.push(hint_bar(v, &p));
    if v.warning.is_some() {
        children.push(warning_at(v));
    }

    root.child(scrim).children(children)
}

fn percent_label(z: Zone) -> String {
    format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0)
}

fn number_chip(n: usize, hovered: bool, armed: bool, p: &Palette, size: f32) -> El {
    let (fill, color) = if hovered {
        (white(0.96), p.on_accent)
    } else if armed {
        (white(0.10), white(0.55))
    } else {
        (white(0.12), white(0.92))
    };
    row().size(size, size).radius(size * 0.3).center().fill(fill)
        .child(text(n.to_string()).font(font(size * 0.5, 750.0)).color(color))
}

fn zone_card(v: &OverlayView, index: usize, zone: Zone, p: &Palette) -> El {
    let target = zone.pixel_rect(v.work);
    let (tx, ty, tw, th) = (target[0], target[1], target[2], target[3]);
    let pad = (tw.min(th) * 0.018).clamp(3.0, 7.0);
    let (x, y, w, h) = (tx + pad, ty + pad, (tw - pad * 2.0).max(4.0), (th - pad * 2.0).max(4.0));
    // 待拖拽态不跟着指针高亮，保持幽灵般的低透明度轮廓；真正开始拖动后才恢复高亮。
    let hovered = !v.armed && v.hovered == Some(index);
    let radius = if hovered { 20.0 } else if v.armed { 12.0 } else { 14.0 };
    let (fill, border, border_w) = if v.armed {
        (Color { r: 0.075, g: 0.105, b: 0.165, a: 0.20 }, white(0.30), 1.25)
    } else if hovered {
        (Color { r: 0.09, g: 0.36, b: 0.84, a: 0.88 }, rgb(170, 218, 255), 3.0)
    } else {
        (Color { r: 0.075, g: 0.105, b: 0.165, a: 0.86 }, p.overlay_card_border, 1.5)
    };

    let card = el().key(format!("zone-{index}")).absolute(x, y).size(w, h).radius(radius).fill(fill).border(border_w, border).clip_rounded(radius);

    // 极小区域只画卡片和角标，避免文字溢出。
    if w < 110.0 || h < 64.0 {
        return card;
    }
    let compact = w < 250.0 || h < 150.0;
    let small = w < 190.0 || h < 104.0;
    if small {
        return card.child(el().absolute(0.0, 0.0).size(w, h).center().child(number_chip(index + 1, hovered, v.armed, p, 26.0)));
    }
    let text_color = if v.armed { white(0.62) } else if hovered { white(1.0) } else { white(0.94) };
    let dim = if v.armed { white(0.44) } else if hovered { white(0.92) } else { white(0.66) };
    let pad_x = if compact { 14.0 } else { 20.0 };
    let pad_y = if compact { 12.0 } else { 18.0 };
    let chip = if compact { 24.0 } else { 28.0 };

    let mut body = col().w_full().h_full().padding(pad_x).py(pad_y).gap(if compact { 4.0 } else { 6.0 });
    let top = row().w_full().center_y().gap(8.0)
        .child(number_chip(index + 1, hovered, v.armed, p, chip))
        .child(el().grow(1.0))
        .child(text(percent_label(zone)).font(font(11.0, 600.0)).color(dim));
    body = body.child(top).child(el().grow(1.0));
    let title_size = if compact { if h < 190.0 { 18.0 } else { 22.0 } } else if h > 330.0 { 30.0 } else { 24.0 };
    body = body.child(text(tf(v.lang, Key::ZoneN, &[&(index + 1).to_string()])).font(font(title_size, 720.0)).color(text_color));
    if h > 150.0 {
        body = body.child(text(format!("{:.0} × {:.0} pt", tw, th)).font(font(if compact { 12.0 } else { 13.5 }, 500.0)).color(dim));
    }
    if !compact {
        let action = tr(v.lang, if hovered { Key::OverlayReleaseHere } else { Key::OverlayDragHere });
        let action_color = if v.armed { white(0.38) } else if hovered { white(0.96) } else { white(0.55) };
        body = body.child(text(action).font(font(13.0, 600.0)).color(action_color));
    }
    card.child(body)
}

fn hint_bar(v: &OverlayView, p: &Palette) -> El {
    if v.hint.is_empty() { return el().key("hint-none"); }
    let [wx, wy, ww, _] = v.work;
    let a = v.armed;
    let dot = if v.warning.is_some() { p.amber } else { p.accent };
    let mut pill = row().h(44.0).px(18.0).radius(22.0).center_y().gap(10.0)
        .fill(Color { r: 0.035, g: 0.05, b: 0.08, a: if a { 0.64 } else { 0.92 } })
        .border(1.0, white(if a { 0.12 } else { 0.14 }))
        .child(el().size(8.0, 8.0).radius(4.0).fill(alpha(dot, if a { 0.78 } else { 1.0 })))
        .child(text(&v.layout_name).font(font(14.0, 700.0)).color(white(if a { 0.80 } else { 0.96 })))
        .child(el().w(1.0).h(16.0).fill(white(if a { 0.14 } else { 0.18 })))
        .child(text(&v.hint).font(font(13.0, 500.0)).color(white(if a { 0.64 } else { 0.82 })));
    if !v.hotkey.is_empty() {
        pill = pill.child(el().grow(1.0)).child(
            row().h(26.0).px(9.0).radius(7.0).center().fill(white(if a { 0.08 } else { 0.10 }))
                .border(1.0, white(if a { 0.12 } else { 0.18 }))
                .child(text(hotkey_label(&v.hotkey)).font(font(12.5, 700.0)).color(white(if a { 0.70 } else { 0.96 }))),
        );
    }
    el().key("hint-bar").absolute(wx, wy + 16.0).size(ww, 48.0).center().child(pill)
}

fn warning_bar(warning: &str, lang: Lang) -> El {
    row().h(36.0).px(16.0).radius(18.0).center().gap(8.0)
        .fill(Color { r: 0.98, g: 0.70, b: 0.25, a: 0.96 })
        .child(text(tr(lang, Key::OverlayPermission)).font(font(12.5, 800.0)).color(rgb(30, 20, 4)))
        .child(text(warning).font(font(12.5, 600.0)).color(rgb(30, 20, 4)))
}

/// 把权限警告放到提示条下面。
fn warning_at(v: &OverlayView) -> El {
    let Some(warning) = &v.warning else { return el().key("warning-none"); };
    let [wx, wy, ww, _] = v.work;
    el().key("warning-row").absolute(wx, wy + 68.0).size(ww, 40.0).center().child(warning_bar(warning, v.lang))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;

    #[test]
    fn percent_label_rounds_to_whole_percent() {
        let z = Zone { x: 0.0, y: 0.0, w: 0.6667, h: 1.0 };
        assert_eq!(percent_label(z), "67% × 100%");
    }

    #[test]
    fn empty_overlay_view_renders_root_only() {
        let engine = Engine::new();
        let mut rt = rune::Runtime::new(
            OverlayUiState { engine, display: 0, view: OverlayView::default() },
            overlay_view,
            (600.0, 400.0),
            rune::Env::new(false, 2.0),
        );
        rt.frame(0.0);
        assert!(rt.find("overlay-root").is_some());
        assert!(rt.find("scrim").is_none());
    }

    #[test]
    fn visible_overlay_renders_scrim_zone_cards_and_hint() {
        let engine = Engine::new();
        let layout = &preset_layouts()[3]; // 四宫格
        let view = OverlayView {
            visible: true,
            layout_name: layout.name.clone(),
            zones: layout.zones.clone(),
            work: [0.0, 25.0, 700.0, 400.0],
            hovered: Some(1),
            hint: "把窗口拖到高亮区域，松开鼠标即可吸附".into(),
            hotkey: "ctrl+alt".into(),
            ..Default::default()
        };
        let mut rt = rune::Runtime::new(
            OverlayUiState { engine, display: 0, view },
            overlay_view,
            (700.0, 425.0),
            rune::Env::new(false, 2.0),
        );
        rt.frame(0.0);
        for key in ["overlay-root", "scrim", "zone-0", "zone-1", "zone-2", "zone-3", "hint-bar"] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
    }

    #[test]
    fn armed_overlay_still_renders_zones_and_hint() {
        let engine = Engine::new();
        let layout = &preset_layouts()[3];
        let view = OverlayView {
            visible: true,
            layout_name: layout.name.clone(),
            zones: layout.zones.clone(),
            armed: true,
            work: [0.0, 25.0, 700.0, 400.0],
            hint: "直接拖动窗口到区域，松开鼠标即可吸附".into(),
            hotkey: "ctrl+alt".into(),
            ..Default::default()
        };
        let mut rt = rune::Runtime::new(
            OverlayUiState { engine, display: 0, view },
            overlay_view,
            (700.0, 425.0),
            rune::Env::new(false, 2.0),
        );
        rt.frame(0.0);
        for key in ["overlay-root", "scrim", "zone-0", "zone-3", "hint-bar"] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
    }
}
