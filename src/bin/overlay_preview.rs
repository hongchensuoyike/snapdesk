//! 叠加层设计预览工具（不随主程序启动）：在假桌面上渲染 overlay_view 的各个场景，
//! 用 Rune 的无窗口快照检查视觉效果：
//!   cargo run --bin overlay-preview -- --snap snapshots/overlay-quad.png --scene quad --settle

use rune::{AppSpec, Cx, El, col, el, row, text};

use snapdesk::engine::Engine;
use snapdesk::i18n::Lang;
use snapdesk::model::{Layout, preset_layouts};
use snapdesk::overlay_view::{OverlayUiState, OverlayView, overlay_view};
use snapdesk::ui::theme::{alpha, font, rgb, white};

const W: f32 = 960.0;
const H: f32 = 600.0;
const MENU: f32 = 26.0;
const DOCK: f32 = 44.0;

fn demo_state(scene: &str) -> OverlayUiState {
    let engine = Engine::new();
    let presets = preset_layouts();
    let (layout_idx, hovered, hint, warning) = match scene {
        "quad" => (3, Some(1), "把窗口拖到高亮区域，松开鼠标即可吸附", None),
        "work" => (4, Some(2), "把窗口拖到高亮区域，松开鼠标即可吸附", None),
        "halves" => (0, Some(0), "把窗口拖到高亮区域，松开鼠标即可吸附", None),
        "select" => (1, Some(0), "把鼠标移到另一个区域，松开即可吸附", None),
        "warning" => (0, None, "把窗口拖到高亮区域，松开鼠标即可吸附", Some("尚未授权「辅助功能」：请在 SnapDesk 主窗口中点「去授权」")),
        "armed" => (3, Some(1), "直接拖动窗口到区域，松开鼠标即可吸附", None),
        _ => (3, Some(0), "把窗口拖到高亮区域，松开鼠标即可吸附", None),
    };
    let layout: &Layout = &presets[layout_idx];
    OverlayUiState {
        engine,
        display: 0,
        view: OverlayView {
            visible: true,
            layout_name: layout.name.clone(),
            lang: Lang::ZhHans,
            zones: layout.zones.clone(),
            work: [0.0, MENU, W, H - MENU - DOCK],
            hovered,
            armed: scene == "armed",
            hint: hint.into(),
            warning: warning.map(str::to_owned),
            hotkey: "ctrl+alt".into(),
        },
    }
}

fn init() -> OverlayUiState { demo_state("halves") }
fn s_halves(s: &mut OverlayUiState) { *s = demo_state("halves"); }
fn s_quad(s: &mut OverlayUiState) { *s = demo_state("quad"); }
fn s_work(s: &mut OverlayUiState) { *s = demo_state("work"); }
fn s_select(s: &mut OverlayUiState) { *s = demo_state("select"); }
fn s_warning(s: &mut OverlayUiState) { *s = demo_state("warning"); }
fn s_armed(s: &mut OverlayUiState) { *s = demo_state("armed"); }

const SCENES: &[(&str, fn(&mut OverlayUiState))] = &[
    ("halves", s_halves), ("quad", s_quad), ("work", s_work),
    ("select", s_select), ("warning", s_warning), ("armed", s_armed),
];

fn fake_menubar() -> El {
    row().absolute(0.0, 0.0).w_full().h(MENU).px(16.0).center_y().gap(16.0)
        .fill(white(0.10))
        .child(text("访达").font(font(12.0, 750.0)).color(white(0.95)))
        .child(text("文件").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("编辑").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("显示").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("前往").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("窗口").font(font(12.0, 500.0)).color(white(0.82)))
        .child(text("帮助").font(font(12.0, 500.0)).color(white(0.82)))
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
            .child(el().w(10.0).h(1.0))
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

fn demo_view(s: &OverlayUiState, cx: &mut Cx<OverlayUiState>) -> El {
    let desktop = el().key("demo-desktop").w_full().h_full().gradient(rgb(46, 86, 166), rgb(86, 52, 142))
        .child(el().absolute(80.0, 90.0).size(380.0, 380.0).radius(190.0).fill(alpha(rgb(90, 200, 255), 0.20)))
        .child(el().absolute(520.0, 210.0).size(460.0, 460.0).radius(230.0).fill(alpha(rgb(255, 130, 190), 22.0 / 255.0)))
        .child(fake_window(150.0, 120.0, 470.0, 330.0, "设计稿 — Figma", rgb(76, 154, 255)))
        .child(fake_window(560.0, 190.0, 320.0, 290.0, "笔记", rgb(61, 214, 140)))
        .child(fake_menubar())
        .child(fake_dock());
    // overlay_view 的根是一块 w_full × h_full 的画布；放在绝对定位的覆盖层里，避免被桌面图层挤出窗口。
    el().key("demo-root").w_full().h_full().child(desktop)
        .child(el().absolute(0.0, 0.0).w_full().h_full().child(overlay_view(s, cx)))
}

fn main() {
    rune::run(AppSpec {
        scenes: SCENES,
        ..AppSpec::new("SnapDesk 叠加层预览", (W, H), init, demo_view)
    });
}
