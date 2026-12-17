//! 主界面的无窗口交互测试：策略列表管理、只读预览不能编辑、全屏编辑入口、开关不重复出现。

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

    let (dl, _) = rt.presented("delete-layout").expect("删除按钮已显示");
    let (ed, _) = rt.presented("desktop-edit").expect("全屏编辑按钮已显示");
    assert!(dl[0] + dl[1] <= ed[0], "删除按钮应在全屏编辑左侧: delete={dl:?} edit={ed:?}");
    assert!((dl[1] + dl[3] * 0.5 - (ed[1] + ed[3] * 0.5)).abs() < 1.0, "删除与全屏编辑应在同一行");

    rt.click("layout-item-2");
    step(&mut rt);
    assert_eq!(rt.state.config.active_layout().name, "三列并排");

    rt.click("new-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 7);
    assert_eq!(rt.state.config.active_layout().name, "自定义策略 7");
    assert_eq!(rt.state.name_edit.text, "自定义策略 7");

    assert!(rt.find("duplicate-layout").is_none(), "复制按钮已删除");

    rt.click("delete-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 6);
    assert_eq!(rt.state.config.active_layout().name, "上下对半");
    assert_eq!(rt.state.name_edit.text, "上下对半");

    rt.click("delete-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 5);
}

#[test]
fn enable_switch_is_not_duplicated_in_main_window() {
    let rt = app();
    assert!(rt.find("enable-switch").is_none(), "主窗口不再重复放启用开关，统一由顶部系统栏菜单控制");
    let (dl, _) = rt.presented("delete-layout").expect("删除按钮已显示");
    let (ed, _) = rt.presented("desktop-edit").expect("全屏编辑按钮已显示");
    assert!(dl[0] + dl[1] <= ed[0], "删除按钮应在全屏编辑左侧");
}

#[test]
fn new_layout_starts_from_single_zone_and_desktop_edit_reports_headless_unavailable() {
    let mut rt = app();
    rt.click("desktop-edit");
    step(&mut rt);
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("桌面叠加层不可用"), "notice: {notice}");

    rt.click("new-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.active_layout().name, "自定义策略 7");
    let zones = &rt.state.config.active_layout().zones;
    assert_eq!(zones.len(), 1, "blank builder starts from one full-work-area zone");
    assert_eq!(zones[0], crate::model::Zone::new(0.0, 0.0, 1.0, 1.0));
}

#[test]
fn main_window_preview_is_read_only_without_edit_controls() {
    let mut rt = app();
    for gone in ["split-vertical", "split-horizontal", "add-zone", "remove-zone", "zone-resize-0", "preview-overlay"] {
        assert!(rt.find(gone).is_none(), "main window edit control {gone} should be gone");
    }
    let before = rt.state.config.clone();
    // 预览里的区域块只是展示：点击、拖动都不应改变布局。
    rt.click("canvas-zone-0");
    step(&mut rt);
    assert_eq!(rt.state.config, before, "clicking preview must not edit layout");
    let (r, _) = rt.presented("canvas-zone-0").expect("readonly zone preview presented");
    let (x, y, w, h) = (r[0], r[1], r[2], r[3]);
    let start = (x + w * 0.5, y + h * 0.4);
    rt.pointer_down(start.0, start.1);
    step(&mut rt);
    rt.pointer_move(start.0 + 60.0, start.1 + 30.0);
    step(&mut rt);
    rt.pointer_up(start.0 + 60.0, start.1 + 30.0);
    step(&mut rt);
    assert_eq!(rt.state.config, before, "dragging preview must not edit layout");
}
