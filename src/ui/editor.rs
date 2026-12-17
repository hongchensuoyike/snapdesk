//! 主区中部：当前策略的只读预览。一块安静的“屏幕”，只画区域块，不叠任何文字、编号或百分比。
//! 主窗口不提供画布编辑；所有区域调整都在桌面全屏蒙版编辑器（edit_overlay）里完成。

use rune::{El, el, row};

use crate::i18n::{Key, tf};
use crate::model::Zone;
use crate::state::State;
use crate::ui::theme::{Palette, srgb, white};

const CANVAS_W: f32 = 760.0;
const CANVAS_H: f32 = 548.0;
const INSET: f32 = 14.0;
const GAP: f32 = 4.0;

pub fn editor_card(s: &State, p: &Palette) -> El {
    let zones = s.config.active_layout().zones.clone();
    row().key("editor-card").w_full().center().child(canvas(&zones, s.lang, p))
}

fn canvas(zones: &[Zone], lang: crate::i18n::Lang, _p: &Palette) -> El {
    let mut screen = el().key("screen").size(CANVAS_W, CANVAS_H).radius(20.0)
        .gradient(srgb(31, 34, 43), srgb(16, 18, 24)).border(1.0, white(0.045)).clip_rounded(20.0);
    let gap = if zones.len() > 1 { GAP } else { 0.0 };
    let work_w = CANVAS_W - INSET * 2.0;
    let work_h = CANVAS_H - INSET * 2.0;
    for (i, z) in zones.iter().enumerate() {
        let x = INSET + z.x * work_w + gap;
        let y = INSET + z.y * work_h + gap;
        let w = (z.w * work_w - gap * 2.0).max(4.0);
        let h = (z.h * work_h - gap * 2.0).max(4.0);
        let radius = (w.min(h) * 0.11).min(14.0);
        screen = screen.child(zone_block(i, z, x, y, w, h, radius, lang));
    }
    screen
}

fn zone_block(idx: usize, z: &Zone, x: f32, y: f32, w: f32, h: f32, radius: f32, lang: crate::i18n::Lang) -> El {
    let label = tf(lang, Key::ZoneLabel, &[&(idx + 1).to_string(), &format!("{:.0}", z.w * 100.0), &format!("{:.0}", z.h * 100.0)]);
    el().key(format!("canvas-zone-{idx}")).role("img")
        .label(label)
        .absolute(x, y).size(w, h).radius(radius)
        .fill(white(0.028)).border(1.0, white(0.032))
        .child(el().absolute(0.0, 0.0).size(w, 1.0).fill(white(0.025)))
}
