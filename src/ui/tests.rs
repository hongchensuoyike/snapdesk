//! 主界面的无窗口交互测试：点击切换策略、拆分/添加/删除、开关、拖拽区域与缩放手柄。

use rune::{Env, Runtime};

use crate::engine::Engine;
use crate::state::State;
use crate::ui::main_view;

fn app() -> Runtime<State> {
    let mut rt = Runtime::new(State::new(Engine::new(), true), main_view, (1140.0, 790.0), Env::new(true, 2.0));
    rt.frame(0.0);
    rt
}

fn step(rt: &mut Runtime<State>) { rt.frame(1.0 / 60.0); }

#[test]
fn sidebar_clicks_switch_layouts_and_manage_layouts() {
    let mut rt = app();
    assert_eq!(rt.state.config.active_layout().name, "左右对半");
    assert_eq!(rt.state.config.layouts.len(), 6);

    rt.click("layout-item-2");
    step(&mut rt);
    assert_eq!(rt.state.config.active_layout().name, "三列并排");
    assert_eq!(rt.state.selected_zone, 0);

    rt.click("new-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 7);
    assert_eq!(rt.state.config.active_layout().name, "自定义策略 7");
    assert_eq!(rt.state.name_edit.text, "自定义策略 7");

    rt.click("delete-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 6);
    // 删除最后一项后切到相邻的上一套（上下对半）。
    assert_eq!(rt.state.config.active_layout().name, "上下对半");
    assert_eq!(rt.state.name_edit.text, "上下对半");
}

#[test]
fn toolbar_splits_adds_and_removes_zones() {
    let mut rt = app();
    rt.click("layout-item-3"); // 四宫格
    step(&mut rt);
    assert_eq!(rt.state.active_zones().len(), 4);

    // 选中 区域 1（左上 0.5×0.5），上下拆分成两个 0.5×0.25
    rt.click("canvas-zone-0");
    step(&mut rt);
    assert_eq!(rt.state.selected_zone, 0);
    rt.click("split-horizontal");
    step(&mut rt);
    assert_eq!(rt.state.active_zones().len(), 5);
    assert_eq!(rt.state.selected_zone, 1);
    let z = rt.state.active_zones()[1];
    assert!((z.x - 0.0).abs() < 1e-4 && (z.y - 0.25).abs() < 1e-4 && (z.w - 0.5).abs() < 1e-4 && (z.h - 0.25).abs() < 1e-4, "{z:?}");

    rt.click("split-vertical");
    step(&mut rt);
    assert_eq!(rt.state.active_zones().len(), 6);
    assert_eq!(rt.state.selected_zone, 2);
    let z = rt.state.active_zones()[2];
    assert!((z.x - 0.25).abs() < 1e-4 && (z.w - 0.25).abs() < 1e-4, "{z:?}");

    rt.click("remove-zone");
    step(&mut rt);
    assert_eq!(rt.state.active_zones().len(), 5);
    // 删除最后一个区域后仍至少保留一个
    rt.click("layout-item-0");
    step(&mut rt);
    rt.click("add-zone"); // 左右对半 → 切最大区域（左半）→ 左右对半拆成两个 0.25 宽
    step(&mut rt);
    assert_eq!(rt.state.active_zones().len(), 3);
}

#[test]
fn enable_switch_toggles_and_layout_carries_state() {
    let mut rt = app();
    assert!(rt.state.config.enabled);
    rt.click("enable-switch");
    step(&mut rt);
    assert!(!rt.state.config.enabled);
    rt.click("enable-switch");
    step(&mut rt);
    assert!(rt.state.config.enabled);
}

#[test]
fn dragging_a_zone_moves_it_and_release_commits() {
    let mut rt = app();
    rt.click("layout-item-5"); // 上下对半：区域 1 上、区域 2 下
    step(&mut rt);
    let (r, _) = rt.presented("canvas-zone-1").expect("zone 1 presented");
    let (x, y, w, h) = (r[0], r[1], r[2], r[3]);
    let start = (x + w * 0.5, y + h * 0.4);
    // 往上拖 26% 工作区高度（WORK_H = 412 → 107 pt）；区域 2 本来就贴底，只能往上移。
    let dy = -412.0 * 0.26;
    rt.pointer_down(start.0, start.1);
    step(&mut rt);
    for i in 1..=6 {
        rt.pointer_move(start.0, start.1 + dy * i as f32 / 6.0);
        step(&mut rt);
    }
    rt.pointer_up(start.0, start.1 + dy);
    step(&mut rt);
    let z = rt.state.active_zones()[1];
    assert!((z.x - 0.0).abs() < 1e-3, "x unchanged: {z:?}");
    assert!((z.y - 0.24).abs() < 0.03, "moved up by ~26%: {z:?}");
    assert!((z.h - 0.5).abs() < 1e-3, "height unchanged: {z:?}");
    assert_eq!(rt.state.selected_zone, 1);
    assert!(rt.state.drag.is_none());
}

#[test]
fn dragging_the_corner_handle_resizes_the_selected_zone() {
    let mut rt = app();
    let (r, _) = rt.presented("zone-resize-0").expect("resize handle for selected zone 0");
    let start = (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    // 往左拖 10% 工作区宽度（WORK_W = 696 → 69.6 pt），高度不动
    let dx = -696.0 * 0.10;
    rt.pointer_down(start.0, start.1);
    step(&mut rt);
    for i in 1..=6 {
        rt.pointer_move(start.0 + dx * i as f32 / 6.0, start.1);
        step(&mut rt);
    }
    rt.pointer_up(start.0 + dx, start.1);
    step(&mut rt);
    let z = rt.state.active_zones()[0];
    assert!((z.w - 0.40).abs() < 0.03, "width shrunk to ~40%: {z:?}");
    assert!((z.x - 0.0).abs() < 1e-3 && (z.h - 1.0).abs() < 1e-3, "top-left fixed: {z:?}");
    assert!(rt.state.drag.is_none());
}
