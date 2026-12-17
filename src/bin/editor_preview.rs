//! 桌面编辑器叠加层预览（不随主程序启动）：在假桌面上渲染编辑器蒙版、区域和工具栏，
//! 用 Rune 的无窗口快照检查视觉效果：
//!   cargo run --bin editor-preview -- --snap snapshots/editor-layout.png --scene layout --settle --scale 2

use rune::{AppSpec, Cx, El, col, el, row, text};

use snapdesk::edit_overlay::{EditorUiState, EditorView, editor_overlay_view};
use snapdesk::edit::SplitGuide;
use snapdesk::engine::Engine;
use snapdesk::i18n::Lang;
use snapdesk::model::{Axis, Layout, Zone, preset_layouts};
use snapdesk::ui::theme::{alpha, font, rgb, white};

const W: f32 = 960.0;
const H: f32 = 600.0;
const MENU: f32 = 26.0;
const DOCK: f32 = 44.0;
const WORK: [f32; 4] = [0.0, MENU, W, H - MENU - DOCK];

fn demo_state(scene: &str) -> EditorUiState {
    let presets = preset_layouts();
    let (layout, guide, marquee, marquee_zones, horizontal) = match scene {
        "draw" => {
            let l = Layout::new("edit-draw", "新建策略 · 单击切出区域", vec![Zone::new(0.0, 0.0, 1.0, 1.0)]);
            let g = SplitGuide { axis: Axis::Vertical, zone: l.zones[0], pos: 0.38 };
            (l, Some(g), None, vec![], false)
        }
        "merge" => {
            let l = preset_layouts()[3].clone();
            let m = Zone::new(0.25, 0.08, 0.5, 0.32);
            (l, None, Some(m), vec![0, 1], false)
        }
        "horizontal" => {
            let l = preset_layouts()[0].clone();
            let g = SplitGuide { axis: Axis::Horizontal, zone: l.zones[1], pos: 0.42 };
            (l, Some(g), None, vec![], true)
        }
        "layout" => {
            let l = preset_layouts()[3].clone();
            let g = SplitGuide { axis: Axis::Vertical, zone: l.zones[1], pos: 0.72 };
            (l, Some(g), None, vec![], false)
        }
        _ => (presets[0].clone(), None, None, vec![], false),
    };
    let zones = layout.zones.clone();
    EditorUiState {
        engine: Engine::new(),
        display: 0,
        view: EditorView {
            visible: true,
            name: layout.name.clone(),
            lang: Lang::ZhHans,
            can_confirm: !zones.is_empty(),
            zones,
            work: WORK,
            horizontal,
            guide,
            marquee,
            marquee_zones,
        },
    }
}

fn init() -> EditorUiState { demo_state("layout") }
fn s_layout(s: &mut EditorUiState) { *s = demo_state("layout"); }
fn s_draw(s: &mut EditorUiState) { *s = demo_state("draw"); }
fn s_merge(s: &mut EditorUiState) { *s = demo_state("merge"); }
fn s_horizontal(s: &mut EditorUiState) { *s = demo_state("horizontal"); }

const SCENES: &[(&str, fn(&mut EditorUiState))] = &[("layout", s_layout), ("draw", s_draw), ("merge", s_merge), ("horizontal", s_horizontal)];

fn fake_menubar() -> El {
    row().absolute(0.0, 0.0).w_full().h(MENU).px(16.0).center_y().gap(16.0)
        .fill(white(0.10))
        .child(text("访达").font(font(12.0, 750.0)).color(white(0.95)))
        .child(text("文件").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("编辑").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("显示").font(font(12.0, 500.0)).color(white(0.82)))
        .child(el().grow(1.0))
        .child(text("SnapDesk").font(font(12.0, 650.0)).color(white(0.9)))
        .child(text("9:41").font(font(12.0, 600.0)).color(white(0.9)))
}

fn fake_window(x: f32, y: f32, w: f32, h: f32, title: &str, accent: rune::Color) -> El {
    let mut lines = col().w_full().gap(9.0);
    for i in 0..7 {
        let lw = w * (0.82 - (i % 4) as f32 * 0.13);
        lines = lines.child(el().w(lw).h(9.0).radius(4.5).fill(alpha(accent, 0.55 - (i % 3) as f32 * 0.12)));
    }
    col().absolute(x, y).size(w, h).radius(14.0).fill(rgb(246, 248, 252)).clip_rounded(14.0)
        .child(row().w_full().h(34.0).px(12.0).center_y().gap(7.0).fill(rgb(232, 236, 244))
            .child(el().size(10.0, 10.0).radius(5.0).fill(rgb(255, 95, 86)))
            .child(el().size(10.0, 10.0).radius(5.0).fill(rgb(255, 189, 46)))
            .child(el().size(10.0, 10.0).radius(5.0).fill(rgb(39, 201, 63)))
            .child(text(title).font(font(12.0, 650.0)).color(rgb(70, 80, 96))))
        .child(col().w_full().padding(20.0).gap(12.0)
            .child(el().w(w * 0.42).h(16.0).radius(6.0).fill(alpha(accent, 0.85)))
            .child(lines))
}

fn fake_dock() -> El {
    let app = |c: rune::Color| el().size(32.0, 32.0).radius(8.0).fill(c);
    el().absolute(0.0, H - DOCK).w_full().h(DOCK).center()
        .child(row().h(40.0).px(12.0).radius(14.0).center_y().gap(9.0).fill(white(0.16))
            .child(app(rgb(60, 130, 246))).child(app(rgb(52, 199, 89))).child(app(rgb(255, 159, 10)))
            .child(app(rgb(175, 82, 222))).child(app(rgb(255, 69, 58))))
}

fn demo_view(s: &EditorUiState, cx: &mut Cx<EditorUiState>) -> El {
    let desktop = el().key("demo-desktop").w_full().h_full().gradient(rgb(46, 86, 166), rgb(86, 52, 142))
        .child(el().absolute(80.0, 90.0).size(380.0, 380.0).radius(190.0).fill(alpha(rgb(90, 200, 255), 0.20)))
        .child(el().absolute(520.0, 210.0).size(460.0, 460.0).radius(230.0).fill(alpha(rgb(255, 130, 190), 22.0 / 255.0)))
        .child(fake_window(160.0, 110.0, 460.0, 360.0, "设计稿 — Figma", rgb(76, 154, 255)))
        .child(fake_window(610.0, 130.0, 310.0, 230.0, "笔记", rgb(61, 214, 140)))
        .child(fake_window(610.0, 360.0, 310.0, 200.0, "终端 — zsh", rgb(190, 140, 255)))
        .child(fake_menubar())
        .child(fake_dock());
    el().key("demo-root").w_full().h_full().child(desktop)
        .child(el().absolute(0.0, 0.0).w_full().h_full().child(editor_overlay_view(s, cx)))
}

fn main() {
    rune::run(AppSpec {
        scenes: SCENES,
        ..AppSpec::new("SnapDesk 桌面编辑器预览", (W, H), init, demo_view)
    });
}
