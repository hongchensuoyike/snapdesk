//! 主界面的无窗口交互测试：策略列表管理、工作台布局、全屏编辑入口、开关不重复出现。

use rune::{Env, Runtime};

use crate::engine::Engine;
use crate::state::State;
use crate::ui::main_view;

fn app() -> Runtime<State> {
    let mut rt = Runtime::new(State::new(Engine::new(), true), main_view, (1000.0, 560.0), Env::new(true, 2.0));
    rt.frame(0.0);
    rt
}

fn step(rt: &mut Runtime<State>) { rt.frame(1.0 / 60.0); }

#[test]
fn sidebar_clicks_switch_layouts_and_manage_layouts() {
    let mut rt = app();
    assert_eq!(rt.state.config.active_layout().name, "左右对半");
    assert_eq!(rt.state.config.layouts.len(), 6);

    let (np, _) = rt.presented("new-layout").expect("新建按钮已显示");
    let (dl, _) = rt.presented("delete-layout-0").expect("减号删除按钮已显示");
    assert!((dl[0] + dl[2] * 0.5 - (np[0] + np[2] * 0.5)).abs() < 1.0, "减号应与加号同列对齐: minus={dl:?} plus={np:?}");
    assert!(dl[1] >= np[1] + np[3], "减号应位于加号下方的列表行里: minus={dl:?} plus={np:?}");
    let (row0, _) = rt.presented("layout-item-0").expect("策略行已显示");
    assert!(row0[0] + row0[2] - (dl[0] + dl[2]) >= 4.0, "减号按钮应与策略行右边缘留出内边距: row={row0:?} minus={dl:?}");
    let (ed, _) = rt.presented("desktop-edit").expect("全屏编辑按钮已显示");
    assert!(dl[0] + dl[1] < ed[0], "删除入口已从主区顶部移回左侧列表");

    // 未选中的策略行减号默认透明，指针移上去（悬停）即显示。
    let (dl1, op1) = rt.presented("delete-layout-1").expect("未选中行的减号仍在布局中");
    assert!(op1 < 0.05, "未悬停的减号应隐藏: opacity={op1}");
    let (hx, hy) = rt.find("layout-item-1").expect("策略行可定位");
    rt.pointer_move(hx, hy);
    step(&mut rt);
    let (_, op1) = rt.presented("delete-layout-1").unwrap();
    assert!(op1 > 0.95, "悬停策略行应显示减号: opacity={op1}");
    assert_eq!(rt.state.config.active_layout().name, "左右对半", "悬停不应切换策略");
    assert!(dl1[0] > 0.0, "减号位置有效");

    rt.click("layout-item-2");
    step(&mut rt);
    assert_eq!(rt.state.config.active_layout().name, "三列并排");
    for _ in 0..12 { step(&mut rt); }
    let (_, op0) = rt.presented("delete-layout-0").unwrap();
    let (_, op2) = rt.presented("delete-layout-2").unwrap();
    assert!(op0 < 0.05, "离开后未选中行的减号应隐藏: opacity={op0}");
    assert!(op2 > 0.95, "当前策略行的减号保持显示: opacity={op2}");

    rt.click("new-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 7);
    assert_eq!(rt.state.config.active_layout().name, "自定义策略 7");
    assert_eq!(rt.state.name_edit.text, "自定义策略 7");

    assert!(rt.find("duplicate-layout").is_none(), "复制按钮已删除");

    rt.click("delete-layout-6");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 6);
    assert_eq!(rt.state.config.active_layout().name, "上下对半");
    assert_eq!(rt.state.name_edit.text, "上下对半");

    rt.click("delete-layout-5");
    step(&mut rt);
    assert_eq!(rt.state.config.layouts.len(), 5);
}

#[test]
fn language_switch_updates_ui_state_and_engine_config() {
    let mut rt = app();
    assert_eq!(rt.state.lang, crate::i18n::Lang::ZhHans);
    assert!(rt.find("language-picker").is_some(), "language picker is shown in sidebar");

    rt.state.set_language("en");
    step(&mut rt);
    assert_eq!(rt.state.lang, crate::i18n::Lang::En);
    assert_eq!(rt.state.name_edit.text, "Left & Right");
    assert_eq!(rt.state.engine.config().language, "en");

    // 自定义策略名 / 新策略默认名按当前语言生成；切回中文后内置预设名恢复中文。
    rt.click("new-layout");
    step(&mut rt);
    assert_eq!(rt.state.config.active_layout().name, "Custom Layout 7");
    rt.state.set_language("zh-Hans");
    step(&mut rt);
    assert_eq!(rt.state.lang, crate::i18n::Lang::ZhHans);
    rt.click("layout-item-0");
    step(&mut rt);
    assert_eq!(rt.state.name_edit.text, "左右对半");
}

#[test]
fn enable_switch_is_not_duplicated_in_main_window() {
    let rt = app();
    assert!(rt.find("enable-switch").is_none(), "主窗口不再重复放启用开关，统一由顶部系统栏菜单控制");
    assert!(rt.find("delete-layout").is_none(), "删除不再以文字按钮放在主区顶部");
    let (status, _) = rt.presented("permission-on").expect("权限状态文案已显示");
    let (recheck, _) = rt.presented("recheck-permission").expect("重新检查按钮已显示");
    let status_cy = status[1] + status[3] * 0.5;
    let recheck_cy = recheck[1] + recheck[3] * 0.5;
    assert!((status_cy - recheck_cy).abs() < 1.0, "权限状态与重新检查应在同一行: status={status:?} recheck={recheck:?}");
    assert!(recheck[0] >= status[0] + status[2], "重新检查应紧跟状态文案右侧: status={status:?} recheck={recheck:?}");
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
fn main_window_actions_only_touch_their_own_fields_in_shared_store() {
    let mut rt = app();
    // 模拟系统栏在主窗口 poll 同步前改了配置：主窗口持有的视图副本仍是旧值。
    rt.state.store.update(|c| {
        c.active = "preset-quad".into();
        c.enabled = false;
    }).unwrap();
    // 主窗口改语言：只改 language，不能把 active/enabled 覆盖回旧值。
    rt.state.set_language("en");
    let cfg = rt.state.store.snapshot();
    assert_eq!(cfg.language, "en");
    assert_eq!(cfg.active, "preset-quad");
    assert!(!cfg.enabled);
    assert_eq!(rt.state.config, cfg, "提交后主窗口视图与共享配置一致");
    assert_eq!(rt.state.name_edit.text, "Quad Grid");
}

#[test]
fn rename_targets_the_edited_layout_even_if_active_changed_elsewhere() {
    let mut rt = app();
    let old_id = rt.state.config.active.clone();
    rt.state.store.update(|c| c.active = "preset-quad".into()).unwrap();
    rt.state.name_edit.replace_text("我的对半");
    rt.state.rename_layout();
    let cfg = rt.state.store.snapshot();
    assert_eq!(cfg.active, "preset-quad", "改名不能把系统栏切换的当前策略改回去");
    assert_eq!(cfg.layouts.iter().find(|l| l.id == old_id).unwrap().name, "我的对半");
    assert_eq!(rt.state.name_edit.text, "四宫格", "名称输入框切到共享配置的新当前策略");
}

#[test]
fn hotkey_snap_reads_latest_shared_config_not_stale_window_copy() {
    let mut rt = app();
    rt.state.store.update(|c| c.enabled = false).unwrap();
    assert!(rt.state.config.enabled, "主窗口视图尚未 poll，本地副本仍是旧值");
    rt.state.begin_snap();
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("分屏已暂停"), "应按共享配置的最新值提示已暂停，notice={notice}");
}

#[test]
fn failed_save_rolls_back_view_and_shows_notice() {
    let blocker = std::env::temp_dir().join(format!("snapdesk-ui-save-fail-{}", std::process::id()));
    let _ = std::fs::remove_file(&blocker);
    // 让配置路径的父级变成普通文件，create_dir_all 必然失败。
    std::fs::write(&blocker, b"x").unwrap();
    let store = crate::store::ConfigStore::at_path(crate::model::Config::default(), blocker.join("config.json"));
    let engine = Engine::with_store(store);
    let mut rt = Runtime::new(State::new(engine, true), main_view, (1000.0, 560.0), Env::new(true, 2.0));
    rt.frame(0.0);
    let before = rt.state.config.clone();
    rt.state.set_language("en");
    assert_eq!(rt.state.config, before, "写盘失败时主窗口视图回滚");
    assert_eq!(rt.state.lang, before.lang());
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(!notice.is_empty(), "保存失败要给出提示");
    let _ = std::fs::remove_file(&blocker);
}

#[test]
fn sync_store_pulls_external_change_and_refreshes_name() {
    let mut rt = app();
    rt.state.store.update(|c| {
        c.active = "preset-work".into();
        c.language = "en".into();
    }).unwrap();
    assert!(rt.state.config.active != "preset-work", "主窗口视图同步前还是旧配置");
    assert!(rt.state.sync_store(), "序号变化时应同步并需要重绘");
    assert_eq!(rt.state.config.active, "preset-work");
    assert_eq!(rt.state.lang, crate::i18n::Lang::En);
    let expected = crate::model::display_name(rt.state.config.active_layout(), rt.state.lang);
    assert_eq!(rt.state.name_edit.text, expected);
    assert!(!rt.state.sync_store(), "已同步后不重复重绘");
}

#[test]
fn main_window_is_workbench_without_duplicate_preview() {
    let rt = app();
    for gone in ["screen", "canvas-zone-0", "editor-card", "split-vertical", "split-horizontal", "add-zone", "remove-zone", "zone-resize-0", "preview-overlay"] {
        assert!(rt.find(gone).is_none(), "主窗口不再显示重复预览或画布编辑控件 {gone}");
    }
    for present in ["current-layout-caption", "layout-name", "layout-summary", "edit-cta", "snap-guide", "desktop-edit"] {
        assert!(rt.find(present).is_some(), "工作台缺少 {present}");
    }
    let (summary, _) = rt.presented("layout-summary").expect("区域摘要已显示");
    let (title, _) = rt.presented("layout-name").expect("策略名输入框已显示");
    let (cta, _) = rt.presented("edit-cta").expect("全屏编辑卡片已显示");
    let (btn, _) = rt.presented("desktop-edit").expect("全屏编辑按钮已显示");
    let (guide, _) = rt.presented("snap-guide").expect("吸附说明卡片已显示");
    assert!(summary[1] >= title[1] + title[3], "摘要应在策略名下方: title={title:?} summary={summary:?}");
    assert!(cta[1] >= summary[1] + summary[3], "编辑卡片应在摘要下方: summary={summary:?} cta={cta:?}");
    assert!(guide[1] >= cta[1] + cta[3], "吸附说明应在编辑卡片下方: cta={cta:?} guide={guide:?}");
    let in_cta = btn[0] >= cta[0] && btn[1] >= cta[1]
        && btn[0] + btn[2] <= cta[0] + cta[2] && btn[1] + btn[3] <= cta[1] + cta[3];
    assert!(in_cta, "全屏编辑按钮应在编辑卡片内: cta={cta:?} btn={btn:?}");
    assert!(summary[2] > 40.0, "摘要应有可见宽度: {summary:?}");
}
