//! 桌面全屏策略编辑器叠加层：在整个桌面上加一层半透明蒙版，直接在蒙版上操作分割。
//! 交互仿 PowerToys FancyZones：指针所在区域里默认显示一条竖分割线（按住 Shift 变横线），
//! 单击就在指针位置切开；按住拖动是框选多个区域，松开后自动合并成一个矩形区域。
//! 这是独立于吸附叠加层的交互式 overlay（只有进入编辑模式时才显示），
//! 吸附叠加层仍然保持点击穿透、不抢焦点。

use std::sync::Arc;

use rune::{Color, Cursor, Cx, Drag, El, Key as RuneKey, KeyEvent, Phase, Tx, el, row, text};

use crate::edit::SplitGuide;
use crate::engine::Engine;
use crate::i18n::{Key, Lang, tf, tr};
use crate::model::{Axis, Zone};
use crate::ui::theme::{Palette, alpha, font, rgb, white};

/// 编辑器一帧需要的全部数据（由 Engine 生成，PartialEq 判断是否需要重绘）。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EditorView {
    pub visible: bool,
    pub name: String,
    /// 当前界面语言。
    pub lang: Lang,
    pub zones: Vec<Zone>,
    /// 叠加层本地可用工作区 [x, y, w, h]（点，不含菜单栏和 Dock）。
    pub work: [f32; 4],
    /// 最近一次悬停时 Shift 是否按下（true = 横向分割线）。
    pub horizontal: bool,
    /// 跟随指针的待分割预览线。
    pub guide: Option<SplitGuide>,
    /// 正在框选的矩形（归一化坐标）。
    pub marquee: Option<Zone>,
    /// 框选矩形碰到的区域下标。
    pub marquee_zones: Vec<usize>,
    pub can_confirm: bool,
}

pub struct EditorUiState {
    pub engine: Arc<Engine>,
    pub display: usize,
    pub view: EditorView,
}

pub fn editor_overlay_poll(s: &mut EditorUiState, _t: f64, tx: &mut Tx) -> bool {
    let engine = s.engine.clone();
    engine.poll_edit_overlay(s, tx)
}

pub fn editor_on_key(s: &mut EditorUiState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    let engine = s.engine.clone();
    match &ev.key {
        RuneKey::Escape => { engine.edit_cancel(); true }
        RuneKey::Enter => { engine.edit_confirm(); true }
        _ => false,
    }
}

pub fn editor_overlay_view(s: &EditorUiState, _cx: &mut Cx<EditorUiState>) -> El {
    let root = el().key("editor-root").w_full().h_full();
    let v = &s.view;
    if !v.visible || v.work[2] < 2.0 || v.work[3] < 2.0 { return root; }
    let p = Palette::dark();
    let [wx, wy, ww, wh] = v.work;

    let mut canvas_children: Vec<El> = Vec::with_capacity(v.zones.len() + 10);
    canvas_children.push(
        el().key("editor-scrim").absolute(wx, wy).size(ww, wh)
            .fill(Color { r: 0.025, g: 0.04, b: 0.07, a: 0.46 }),
    );
    canvas_children.push(
        el().key("editor-work-border").absolute(wx, wy).size(ww, wh)
            .border(1.5, alpha(p.accent, 0.62)).radius(10.0),
    );
    for (i, z) in v.zones.iter().enumerate() {
        canvas_children.push(edit_zone(i, *z, v.marquee_zones.contains(&i), v.work));
    }
    if let Some(g) = v.guide {
        canvas_children.extend(guide_lines(g, v.work, &p));
    }
    if let Some(m) = v.marquee {
        canvas_children.push(marquee_rect(m, v.work, &p));
    }

    let canvas = el().key("editor-canvas").absolute(0.0, 0.0).w_full().h_full().hit()
        .on_drag(move |s: &mut EditorUiState, d: &mut Drag, _| {
            match d.phase {
                Phase::Down => s.engine.edit_down(d.x, d.y),
                Phase::Move => s.engine.edit_move(d.x, d.y),
                Phase::Up => s.engine.edit_up(d.x, d.y, d.cancelled()),
            }
        })
        .children(canvas_children);

    root.child(canvas).child(edit_hint_bar(v, &p)).child(edit_toolbar(v, &p))
}

fn edit_zone(index: usize, z: Zone, selected: bool, work: [f32; 4]) -> El {
    let [tx, ty, tw, th] = z.pixel_rect(work);
    let pad = 2.5;
    let (x, y, w, h) = (tx + pad, ty + pad, (tw - pad * 2.0).max(4.0), (th - pad * 2.0).max(4.0));
    let fill = if selected {
        Color { r: 0.20, g: 0.50, b: 0.95, a: 0.46 }
    } else {
        Color { r: 0.16, g: 0.38, b: 0.78, a: 0.22 }
    };
    let border = if selected { rgb(200, 232, 255) } else { white(0.72) };
    let border_w = if selected { 2.5 } else { 1.5 };
    let card = el().key(format!("edit-zone-{index}")).absolute(x, y).size(w, h)
        .radius(10.0).fill(fill).border(border_w, border).clip_rounded(10.0);
    if w < 88.0 || h < 44.0 { return card; }
    let compact = w < 170.0 || h < 86.0;
    let size = if compact { 11.0 } else { 12.5 };
    let chip = row().absolute(8.0, 8.0).h(22.0).px(7.0).radius(6.0).center_y().gap(5.0)
        .fill(Color { r: 0.015, g: 0.03, b: 0.06, a: 0.74 })
        .child(text((index + 1).to_string()).font(font(size, 760.0)).color(white(0.96)))
        .child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0)).font(font(size - 0.5, 580.0)).color(white(0.78)));
    card.child(chip)
}

/// 预览分割线：外层淡光晕 + 内层亮线，横竖都沿所在区域的范围画满。
fn guide_lines(g: SplitGuide, work: [f32; 4], p: &Palette) -> Vec<El> {
    let [wx, wy, ww, wh] = work;
    let (x, y, w, h, cx, cy) = match g.axis {
        Axis::Vertical => {
            let px = wx + g.pos * ww;
            let y0 = wy + g.zone.y * wh;
            let len = ((g.zone.h * wh) - 4.0).max(4.0);
            (px - 1.5, y0 + 2.0, 3.0, len, px, y0 + (len + 4.0) * 0.5)
        }
        Axis::Horizontal => {
            let py = wy + g.pos * wh;
            let x0 = wx + g.zone.x * ww;
            let len = ((g.zone.w * ww) - 4.0).max(4.0);
            (x0 + 2.0, py - 1.5, len, 3.0, x0 + (len + 4.0) * 0.5, py)
        }
    };
    let glow = if g.axis == Axis::Vertical {
        el().key("edit-guide-glow").absolute(cx - 6.0, y - 2.0).size(12.0, h + 4.0)
    } else {
        el().key("edit-guide-glow").absolute(x - 2.0, cy - 6.0).size(w + 4.0, 12.0)
    };
    vec![
        glow.radius(6.0).fill(alpha(p.accent, 0.30)),
        el().key("edit-guide-line").absolute(x, y).size(w, h).radius(1.5).fill(rgb(214, 240, 255)),
    ]
}

fn marquee_rect(m: Zone, work: [f32; 4], p: &Palette) -> El {
    let [rx, ry, rw, rh] = m.pixel_rect(work);
    el().key("edit-marquee").absolute(rx, ry).size(rw.max(2.0), rh.max(2.0)).radius(4.0)
        .fill(alpha(p.accent, 0.14)).border(1.5, p.accent).border_dash(6.0, 4.0)
}

fn edit_hint_bar(v: &EditorView, p: &Palette) -> El {
    let [wx, wy, ww, _] = v.work;
    let pill = row().key("edit-hint").hit().h(42.0).px(16.0).radius(21.0).center_y().gap(10.0)
        .fill(Color { r: 0.02, g: 0.032, b: 0.055, a: 0.92 }).border(1.0, white(0.14))
        .child(el().size(8.0, 8.0).radius(4.0).fill(p.accent))
        .child(text(&v.name).font(font(13.5, 720.0)).color(white(0.96)))
        .child(el().w(1.0).h(15.0).fill(white(0.18)))
        .child(text(tr(v.lang, Key::EditHint))
            .font(font(12.5, 520.0)).color(white(0.84)));
    el().key("edit-hint-bar").absolute(wx, wy + 14.0).size(ww, 44.0).center().child(pill)
}

fn toolbar_button(key: &str, label: &str, enabled: bool, primary: bool, p: &Palette) -> El {
    let b = row().key(key).role("button").label(label).hit().h(34.0).px(12.0).radius(9.0).center_y().gap(5.0);
    if !enabled {
        return b.fill(white(0.035)).border(1.0, white(0.08)).disabled(true)
            .child(text(label).font(font(12.5, 620.0)).color(white(0.30)));
    }
    if primary {
        b.fill(p.accent).border(1.0, white(0.24)).hover_fill(white(0.92)).cursor(Cursor::Pointer)
            .child(text(label).font(font(12.5, 720.0)).color(p.on_accent))
    } else {
        b.fill(white(0.08)).border(1.0, white(0.14)).hover_fill(white(0.15)).cursor(Cursor::Pointer)
            .child(text(label).font(font(12.5, 620.0)).color(white(0.92)))
    }
}

fn edit_toolbar(v: &EditorView, p: &Palette) -> El {
    let [wx, wy, ww, wh] = v.work;
    let mut info = row().gap(8.0).center_y()
        .child(text(tf(v.lang, Key::ZoneCount, &[&v.zones.len().to_string()])).font(font(12.5, 680.0)).color(white(0.94)))
        .child(el().w(1.0).h(14.0).fill(white(0.16)))
        .child(text(tr(v.lang, if v.horizontal { Key::EditDirectionH } else { Key::EditDirectionV }))
            .font(font(11.5, 580.0)).color(rgb(150, 196, 250)));
    if v.marquee_zones.len() >= 2 {
        info = info
            .child(el().w(1.0).h(14.0).fill(white(0.16)))
            .child(text(tf(v.lang, Key::EditMergeCount, &[&v.marquee_zones.len().to_string()]))
                .font(font(11.5, 660.0)).color(white(0.96)));
    }

    let mut cancel = toolbar_button("edit-cancel", tr(v.lang, Key::Cancel), true, false, p);
    cancel = cancel.on_press(|s: &mut EditorUiState| { s.engine.edit_cancel(); });
    let mut confirm = toolbar_button("edit-confirm", tr(v.lang, Key::DoneSave), v.can_confirm, true, p);
    if v.can_confirm { confirm = confirm.on_press(|s: &mut EditorUiState| { s.engine.edit_confirm(); }); }

    let pill = row().key("edit-toolbar").hit().h(50.0).px(10.0).radius(25.0).center_y().gap(6.0)
        .fill(Color { r: 0.02, g: 0.032, b: 0.055, a: 0.94 }).border(1.0, white(0.14))
        .child(info)
        .child(el().w(1.0).h(20.0).fill(white(0.16)))
        .child(cancel).child(confirm);
    let ty = (wy + wh - 62.0).max(wy + 62.0);
    el().key("edit-toolbar-bar").absolute(wx, ty).size(ww, 50.0).center().child(pill)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;
    use crate::model::Config;

    fn runtime(view: EditorView) -> rune::Runtime<EditorUiState> {
        rune::Runtime::new(
            EditorUiState { engine: Engine::new(), display: 0, view },
            editor_overlay_view,
            (960.0, 725.0),
            rune::Env::new(false, 2.0),
        )
    }

    #[test]
    fn empty_editor_view_renders_root_only() {
        let mut rt = runtime(EditorView::default());
        rt.frame(0.0);
        assert!(rt.find("editor-root").is_some());
        assert!(rt.find("editor-canvas").is_none());
    }

    #[test]
    fn visible_editor_renders_mask_zones_guide_marquee_toolbar() {
        let layout = &preset_layouts()[0];
        let view = EditorView {
            visible: true,
            name: layout.name.clone(),
            lang: Lang::ZhHans,
            zones: layout.zones.clone(),
            work: [0.0, 25.0, 960.0, 700.0],
            horizontal: false,
            guide: Some(SplitGuide { axis: Axis::Vertical, zone: layout.zones[0], pos: 0.3 }),
            marquee: Some(Zone::new(0.1, 0.1, 0.5, 0.3)),
            marquee_zones: vec![0, 1],
            can_confirm: true,
        };
        let mut rt = runtime(view);
        rt.frame(0.0);
        for key in ["editor-root", "editor-canvas", "editor-scrim", "edit-zone-0", "edit-zone-1",
                    "edit-guide-glow", "edit-guide-line", "edit-marquee", "edit-hint-bar",
                    "edit-toolbar", "edit-cancel", "edit-confirm"] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
    }

    fn interactive(engine: std::sync::Arc<Engine>) -> rune::Runtime<EditorUiState> {
        let mut state = EditorUiState { engine, display: 0, view: EditorView::default() };
        let mut tx = Tx::default();
        editor_overlay_poll(&mut state, 0.0, &mut tx);
        let mut rt = rune::Runtime::new(state, editor_overlay_view, (960.0, 725.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        rt
    }

    fn step(rt: &mut rune::Runtime<EditorUiState>) { rt.frame(1.0 / 60.0); }

    #[test]
    fn clicking_editor_overlay_splits_the_zone_at_pointer() {
        let engine = Engine::new();
        let config = Config::default(); // 左右对半
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 25.0, 960.0, 700.0], &config);
        let mut rt = interactive(engine.clone());
        // 左半区（0..480）里 x=240（归一化 0.25），y=300
        rt.pointer_down(240.0, 300.0);
        step(&mut rt);
        rt.pointer_up(240.0, 300.0);
        step(&mut rt);
        let edit = engine.editor.state.lock().unwrap();
        let st = edit.as_ref().expect("still editing");
        assert_eq!(st.layout.zones.len(), 3, "left half was split into two quarters");
        let left = st.layout.zones[0];
        assert!((left.w - 0.25).abs() < 0.005, "{left:?}");
        assert!((st.layout.zones[1].x - 0.25).abs() < 0.005);
    }

    #[test]
    fn dragging_editor_overlay_marquee_auto_merges_selected_zones() {
        let engine = Engine::new();
        let config = Config::default(); // 左右对半
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 25.0, 960.0, 700.0], &config);
        let mut rt = interactive(engine.clone());
        // 从左半区拖到越过中线，框住左右两个区域
        rt.pointer_down(60.0, 200.0);
        step(&mut rt);
        rt.pointer_move(300.0, 260.0);
        step(&mut rt);
        rt.pointer_move(500.0, 300.0);
        step(&mut rt);
        rt.pointer_up(500.0, 300.0);
        step(&mut rt);
        let edit = engine.editor.state.lock().unwrap();
        let st = edit.as_ref().expect("still editing");
        assert_eq!(st.layout.zones.len(), 1, "two selected halves merged into one");
        let z = st.layout.zones[0];
        assert!((z.x).abs() < 0.002 && (z.y).abs() < 0.002 && (z.w - 1.0).abs() < 0.002 && (z.h - 1.0).abs() < 0.002, "{z:?}");
    }

    #[test]
    fn toolbar_cancel_button_closes_editor() {
        let engine = Engine::new();
        let config = Config::default();
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 25.0, 960.0, 700.0], &config);
        let mut rt = interactive(engine.clone());
        let (r, _) = rt.presented("edit-cancel").expect("cancel button presented");
        let (cx, cy) = (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
        rt.pointer_down(cx, cy);
        step(&mut rt);
        rt.pointer_up(cx, cy);
        step(&mut rt);
        assert!(!engine.is_editing(), "cancel button closed editor");
    }
}
