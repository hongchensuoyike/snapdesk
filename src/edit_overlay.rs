//! 桌面全屏策略编辑器叠加层：在半透明蒙版上直接画区域、拖分割线、拆分与保存。
//! 这是独立于吸附叠加层的交互式 overlay（只有进入编辑模式时才显示），
//! 吸附叠加层仍然保持点击穿透、不抢焦点。

use std::sync::Arc;

use rune::{Color, Cursor, Cx, Drag, El, Key, KeyEvent, Phase, Tx, el, row, text};

use crate::engine::Engine;
use crate::model::{Axis, Zone};
use crate::ui::theme::{Palette, alpha, font, rgb, white};

/// 编辑器一帧需要的全部数据（由 Engine 生成，PartialEq 判断是否需要重绘）。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EditorView {
    pub visible: bool,
    pub name: String,
    pub zones: Vec<Zone>,
    pub selected: Option<usize>,
    /// 叠加层本地可用工作区 [x, y, w, h]（点，不含菜单栏和 Dock）。
    pub work: [f32; 4],
    /// 在空白处拖动时的新区域预览。
    pub preview: Option<Zone>,
    pub can_confirm: bool,
}

pub struct EditorUiState {
    pub engine: Arc<Engine>,
    pub display: usize,
    pub view: EditorView,
}

pub fn editor_overlay_poll(s: &mut EditorUiState, _t: f64, _tx: &mut Tx) -> bool {
    let engine = s.engine.clone();
    engine.poll_edit_overlay(s)
}

pub fn editor_on_key(s: &mut EditorUiState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    let engine = s.engine.clone();
    match &ev.key {
        Key::Escape => { engine.edit_cancel(); true }
        Key::Enter => { engine.edit_confirm(); true }
        Key::Backspace | Key::Delete => { engine.edit_remove(); true }
        Key::Text(t) if !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt) => match t.to_ascii_lowercase().as_str() {
            "v" => { engine.edit_split(Axis::Vertical); true }
            "h" => { engine.edit_split(Axis::Horizontal); true }
            _ => false,
        },
        _ => false,
    }
}

pub fn editor_overlay_view(s: &EditorUiState, _cx: &mut Cx<EditorUiState>) -> El {
    let root = el().key("editor-root").w_full().h_full();
    let v = &s.view;
    if !v.visible || v.work[2] < 2.0 || v.work[3] < 2.0 { return root; }
    let p = Palette::dark();
    let [wx, wy, ww, wh] = v.work;

    let mut canvas_children: Vec<El> = Vec::with_capacity(v.zones.len() + 12);
    canvas_children.push(
        el().key("editor-scrim").absolute(wx, wy).size(ww, wh)
            .fill(Color { r: 0.025, g: 0.04, b: 0.07, a: 0.24 }),
    );
    canvas_children.push(
        el().key("editor-work-border").absolute(wx, wy).size(ww, wh)
            .border(1.5, alpha(p.accent, 0.45)).radius(10.0),
    );
    for (i, z) in v.zones.iter().enumerate() {
        canvas_children.push(edit_zone(i, *z, v.selected == Some(i), v.work, &p));
    }
    if let Some(z) = v.preview {
        let [rx, ry, rw, rh] = z.pixel_rect(v.work);
        canvas_children.push(
            el().key("edit-preview").absolute(rx + 2.0, ry + 2.0)
                .size((rw - 4.0).max(4.0), (rh - 4.0).max(4.0))
                .radius(10.0).fill(alpha(p.accent, 0.18)).border(2.0, p.accent).border_dash(6.0, 4.0),
        );
    }
    if let Some(i) = v.selected {
        if let Some(z) = v.zones.get(i).copied() {
            canvas_children.extend(zone_handles(*z, v.work, &p));
        }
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

fn edit_zone(index: usize, z: Zone, selected: bool, work: [f32; 4], p: &Palette) -> El {
    let [tx, ty, tw, th] = z.pixel_rect(work);
    let pad = 2.5;
    let (x, y, w, h) = (tx + pad, ty + pad, (tw - pad * 2.0).max(4.0), (th - pad * 2.0).max(4.0));
    let fill = if selected {
        Color { r: 0.16, g: 0.42, b: 0.88, a: 0.26 }
    } else {
        Color { r: 0.16, g: 0.38, b: 0.78, a: 0.14 }
    };
    let border = if selected { rgb(170, 218, 255) } else { white(0.66) };
    let border_w = if selected { 2.5 } else { 1.5 };
    let card = el().key(format!("edit-zone-{index}")).absolute(x, y).size(w, h)
        .radius(10.0).fill(fill).border(border_w, border).clip_rounded(10.0);
    if w < 96.0 || h < 52.0 { return card; }
    let compact = w < 180.0 || h < 96.0;
    let size = if compact { 11.0 } else { 12.5 };
    let chip = row().absolute(8.0, 8.0).h(22.0).px(7.0).radius(6.0).center_y().gap(5.0)
        .fill(Color { r: 0.015, g: 0.03, b: 0.06, a: 0.74 })
        .child(text((index + 1).to_string()).font(font(size, 760.0)).color(white(0.96)))
        .child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0)).font(font(size - 0.5, 580.0)).color(white(0.78)));
    card.child(chip)
}

fn zone_handles(z: Zone, work: [f32; 4], p: &Palette) -> Vec<El> {
    let [x, y, w, h] = z.pixel_rect(work);
    let mut out = Vec::with_capacity(8);
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)];
    for (n, (cx, cy)) in corners.into_iter().enumerate() {
        out.push(
            el().key(format!("edit-handle-{n}")).absolute(cx - 5.0, cy - 5.0).size(10.0, 10.0)
                .radius(3.0).fill(white(0.97)).border(1.5, p.accent),
        );
    }
    // 四条边中点的拖拽提示条
    let bars = [
        (x + w * 0.5 - 12.0, y - 2.0, 24.0, 4.0),
        (x + w * 0.5 - 12.0, y + h - 2.0, 24.0, 4.0),
        (x - 2.0, y + h * 0.5 - 12.0, 4.0, 24.0),
        (x + w - 2.0, y + h * 0.5 - 12.0, 4.0, 24.0),
    ];
    for (n, (bx, by, bw, bh)) in bars.into_iter().enumerate() {
        out.push(
            el().key(format!("edit-edge-{n}")).absolute(bx, by).size(bw, bh).radius(2.0)
                .fill(white(0.92)).border(1.0, p.accent),
        );
    }
    out
}

fn edit_hint_bar(v: &EditorView, p: &Palette) -> El {
    let [wx, wy, ww, _] = v.work;
    let pill = row().key("edit-hint").hit().h(42.0).px(16.0).radius(21.0).center_y().gap(10.0)
        .fill(Color { r: 0.02, g: 0.032, b: 0.055, a: 0.92 }).border(1.0, white(0.14))
        .child(el().size(8.0, 8.0).radius(4.0).fill(p.accent))
        .child(text(&v.name).font(font(13.5, 720.0)).color(white(0.96)))
        .child(el().w(1.0).h(15.0).fill(white(0.18)))
        .child(text("桌面编辑：拖空白处画区域 · 拖分割线或边缘调大小 · 拖动区域移动")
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
    let selected = v.selected.and_then(|i| v.zones.get(i).copied().map(|z| (i, z)));
    let has_sel = selected.is_some();
    let mut info = row().gap(8.0).center_y();
    if let Some((i, z)) = selected {
        info = info
            .child(text(format!("已选 区域 {}", i + 1)).font(font(12.5, 680.0)).color(white(0.94)))
            .child(text(format!("{:.0}% × {:.0}%", z.w * 100.0, z.h * 100.0))
                .font(font(11.5, 600.0)).color(rgb(150, 196, 250)));
    } else {
        info = info.child(text(if v.zones.is_empty() { "在空白处拖动即可画出第一个区域" } else { "点击区域选中，或在空白处拖出新区域" })
            .font(font(12.0, 560.0)).color(white(0.72)));
    }

    let mut split_v = toolbar_button("edit-split-v", "左右拆分", has_sel, false, p);
    if has_sel { split_v = split_v.on_press(|s: &mut EditorUiState| { s.engine.edit_split(Axis::Vertical); }); }
    let mut split_h = toolbar_button("edit-split-h", "上下拆分", has_sel, false, p);
    if has_sel { split_h = split_h.on_press(|s: &mut EditorUiState| { s.engine.edit_split(Axis::Horizontal); }); }
    let mut remove = toolbar_button("edit-remove", "删除区域", has_sel, false, p);
    if has_sel { remove = remove.on_press(|s: &mut EditorUiState| { s.engine.edit_remove(); }); }
    let mut cancel = toolbar_button("edit-cancel", "取消", true, false, p);
    cancel = cancel.on_press(|s: &mut EditorUiState| { s.engine.edit_cancel(); });
    let mut confirm = toolbar_button("edit-confirm", "完成并保存", v.can_confirm, true, p);
    if v.can_confirm { confirm = confirm.on_press(|s: &mut EditorUiState| { s.engine.edit_confirm(); }); }

    let pill = row().key("edit-toolbar").hit().h(50.0).px(10.0).radius(25.0).center_y().gap(6.0)
        .fill(Color { r: 0.02, g: 0.032, b: 0.055, a: 0.94 }).border(1.0, white(0.14))
        .child(info)
        .child(el().w(1.0).h(20.0).fill(white(0.16)))
        .child(split_v).child(split_h).child(remove)
        .child(el().w(1.0).h(20.0).fill(white(0.16)))
        .child(cancel).child(confirm);
    let ty = (wy + wh - 62.0).max(wy + 62.0);
    el().key("edit-toolbar-bar").absolute(wx, ty).size(ww, 50.0).center().child(pill)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;

    fn runtime(view: EditorView) -> rune::Runtime<EditorUiState> {
        rune::Runtime::new(
            EditorUiState { engine: Engine::new(), display: 0, view },
            editor_overlay_view,
            (1000.0, 800.0),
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
    fn visible_editor_renders_mask_zones_handles_toolbar_and_preview() {
        let layout = &preset_layouts()[0];
        let view = EditorView {
            visible: true,
            name: layout.name.clone(),
            zones: layout.zones.clone(),
            selected: Some(0),
            work: [0.0, 25.0, 1000.0, 750.0],
            preview: Some(Zone::new(0.1, 0.1, 0.2, 0.2)),
            can_confirm: true,
        };
        let mut rt = runtime(view);
        rt.frame(0.0);
        for key in ["editor-root", "editor-canvas", "editor-scrim", "edit-zone-0", "edit-zone-1",
                    "edit-handle-0", "edit-preview", "edit-hint-bar", "edit-toolbar",
                    "edit-split-v", "edit-split-h", "edit-remove", "edit-cancel", "edit-confirm"] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
    }
}
