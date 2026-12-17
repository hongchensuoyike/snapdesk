//! 主窗口状态与所有界面动作（选策略/编辑区域/拖拽/开关/权限/快捷键回调）。

use std::sync::Arc;
use std::time::Duration;

use rune::{Drag, GlobalShortcutEvent, Phase, ShortcutPhase, TextEdit, Tx};

use crate::engine::{BeginOutcome, Engine, ResultInfo};
use crate::model::{Axis, Config, Zone};
use crate::native;
use crate::store;

// 编辑器画布几何（点）。屏幕在画布里四周留 12 pt 边距，顶部 14 pt 是假菜单栏，区域只排在工作区里。
pub const CANVAS_W: f32 = 720.0;
pub const CANVAS_H: f32 = 450.0;
pub const SCREEN_X: f32 = 12.0;
pub const SCREEN_Y: f32 = 12.0;
pub const MENU_H: f32 = 14.0;
pub const SCREEN_W: f32 = CANVAS_W - SCREEN_X * 2.0;
pub const SCREEN_H: f32 = CANVAS_H - SCREEN_Y * 2.0;
pub const WORK_OX: f32 = SCREEN_X;
pub const WORK_OY: f32 = SCREEN_Y + MENU_H;
pub const WORK_W: f32 = SCREEN_W;
pub const WORK_H: f32 = SCREEN_H - MENU_H;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragKind { Move, Resize }

#[derive(Clone, Copy, Debug)]
pub struct ZoneDrag {
    pub zone: usize,
    pub kind: DragKind,
    pub orig: Zone,
}

pub struct State {
    pub engine: Arc<Engine>,
    pub config: Config,
    pub selected_zone: usize,
    pub name_edit: TextEdit,
    pub drag: Option<ZoneDrag>,
    pub permission_trusted: bool,
    /// 非空表示一条需要展示的本地提示（保存失败、预览不可用等）。
    pub notice: Option<String>,
    pub headless: bool,
    pub status: ResultInfo,
    pub scene: &'static str,
}

impl State {
    pub fn new(engine: Arc<Engine>, headless: bool) -> Self {
        // 无窗口快照用内置默认配置，保证画面稳定可复现；真实运行读取用户配置。
        let config = if headless { Config::default() } else { store::load() };
        let mut name_edit = TextEdit::default();
        name_edit.replace_text(config.active_layout().name.clone());
        let trusted = if headless { true } else { native::is_trusted() };
        let status = engine.result();
        engine.set_config(&config);
        Self {
            engine, config, selected_zone: 0, name_edit, drag: None, permission_trusted: trusted,
            notice: None, headless, status, scene: "default",
        }
    }

    pub fn apply_scene(&mut self, name: &'static str) {
        self.scene = name;
        match name {
            "focus" => {
                self.config.active = "preset-work".into();
                self.permission_trusted = true;
                self.selected_zone = 1;
                self.name_edit.replace_text(self.config.active_layout().name.clone());
            }
            "custom" => {
                // 在一套自定义配置里展示：左列上下、右列上下与一个空出的位置
                {
                    let l = self.config.active_layout_mut();
                    l.name = "写代码 + 查文档".into();
                    l.id = "custom-demo".into();
                    l.zones = vec![
                        Zone { x: 0.0, y: 0.0, w: 0.62, h: 1.0 },
                        Zone { x: 0.62, y: 0.0, w: 0.38, h: 0.5 },
                        Zone { x: 0.62, y: 0.5, w: 0.38, h: 0.5 },
                    ];
                }
                self.config.active = "custom-demo".into();
                self.selected_zone = 2;
                self.name_edit.replace_text("写代码 + 查文档");
            }
            "denied" => {
                self.permission_trusted = false;
                self.status = ResultInfo { seq: 999, ok: false, message: "吸附失败：未授权「辅助功能」，无法移动其他 App 的窗口".into() };
            }
            "disabled" => {
                self.config.enabled = false;
            }
            "snapped" => {
                self.status = ResultInfo { seq: 999, ok: true, message: "已吸附「Safari」到「左右对半」· 区域 2".into() };
            }
            "failed" => {
                self.status = ResultInfo { seq: 999, ok: false, message: "吸附失败：指针下没有可吸附的窗口".into() };
            }
            _ => {}
        }
    }

    pub fn persist(&mut self) {
        self.engine.set_config(&self.config);
        if self.headless { return; }
        match store::save(&self.config) {
            Ok(()) => self.notice = None,
            Err(err) => {
                eprintln!("snapdesk: {err}");
                self.notice = Some(err);
            }
        }
    }

    pub fn refresh_permission(&mut self) {
        if self.headless {
            self.permission_trusted = self.scene != "denied";
            return;
        }
        self.permission_trusted = native::is_trusted();
    }

    /// 「去授权」：弹出系统辅助功能授权提示，并打开系统设置对应页面。
    pub fn request_permission(&mut self) {
        if self.headless { self.permission_trusted = true; return; }
        let ok = native::prompt_trust();
        if !ok { native::open_accessibility_settings(); }
        self.refresh_permission();
        self.poll_status();
    }

    fn poll_status(&mut self) {
        if self.headless { return; }
        let latest = self.engine.result();
        if latest.seq != self.status.seq { self.status = latest; }
    }

    // ----- 快捷键（全局 hold 回调） -----

    pub fn on_hotkey(&mut self, ev: GlobalShortcutEvent) {
        match ev.phase {
            ShortcutPhase::Pressed => self.begin_snap(),
            ShortcutPhase::Released => self.engine.release_hotkey(),
        }
    }

    pub fn begin_snap(&mut self) {
        match self.engine.begin(&self.config) {
            BeginOutcome::Shown => { self.notice = None; }
            BeginOutcome::Disabled => { self.notice = Some("分屏已暂停：打开右上角的「启用」开关后再试".into()); }
            BeginOutcome::AlreadyActive => {}
            BeginOutcome::Unavailable => { self.notice = Some("叠加层不可用：当前运行环境没有可用的屏幕".into()); }
        }
        if !self.headless { self.permission_trusted = native::is_trusted(); }
    }

    // ----- 策略列表 -----

    pub fn select_layout(&mut self, idx: usize) {
        let Some(layout) = self.config.layouts.get(idx) else { return };
        if self.config.active == layout.id { return; }
        self.engine.cancel();
        self.config.active = layout.id.clone();
        self.selected_zone = 0;
        self.drag = None;
        self.name_edit.replace_text(layout.name.clone());
        self.persist();
    }

    pub fn rename_layout(&mut self) {
        let name = self.name_edit.text.trim().to_string();
        let name = if name.is_empty() { "未命名策略".to_string() } else { name };
        if self.config.active_layout().name == name { return; }
        self.config.active_layout_mut().name = name;
        self.persist();
    }

    pub fn duplicate_layout(&mut self) {
        self.engine.cancel();
        self.config.duplicate_active();
        self.selected_zone = 0;
        self.drag = None;
        self.name_edit.replace_text(self.config.active_layout().name.clone());
        self.persist();
    }

    pub fn delete_layout(&mut self) {
        if self.config.layouts.len() <= 1 { return; }
        self.engine.cancel();
        if self.config.remove_active() {
            self.selected_zone = 0;
            self.drag = None;
            self.name_edit.replace_text(self.config.active_layout().name.clone());
            self.persist();
        }
    }

    pub fn reset_defaults(&mut self) {
        self.engine.cancel();
        self.config.reset_presets();
        self.selected_zone = 0;
        self.drag = None;
        self.name_edit.replace_text(self.config.active_layout().name.clone());
        self.persist();
    }

    pub fn toggle_enabled(&mut self) {
        self.config.enabled = !self.config.enabled;
        if !self.config.enabled { self.engine.cancel(); }
        self.persist();
    }

    pub fn preview(&mut self) {
        match self.engine.preview(&self.config) {
            BeginOutcome::Shown => { self.notice = None; }
            BeginOutcome::Unavailable => { self.notice = Some("叠加层不可用：当前运行环境没有可用的屏幕".into()); }
            _ => {}
        }
    }

    // ----- 区域编辑 -----

    pub fn active_zones(&self) -> &[Zone] { &self.config.active_layout().zones }

    pub fn select_zone(&mut self, idx: usize) {
        if idx < self.active_zones().len() && self.selected_zone != idx {
            self.selected_zone = idx;
        }
    }

    pub fn split_selected(&mut self, axis: Axis) {
        let idx = self.selected_zone;
        if let Some(new_idx) = self.config.active_layout_mut().split_zone(idx, axis) {
            self.selected_zone = new_idx;
            self.drag = None;
            self.persist();
        }
    }

    pub fn add_zone(&mut self) {
        if let Some(idx) = self.config.active_layout_mut().add_zone() {
            self.selected_zone = idx;
            self.drag = None;
            self.persist();
        }
    }

    pub fn remove_selected(&mut self) {
        let idx = self.selected_zone;
        let layout = self.config.active_layout_mut();
        if layout.remove_zone(idx) {
            self.selected_zone = idx.min(layout.zones.len().saturating_sub(1));
            self.drag = None;
            self.persist();
        }
    }

    /// 区域拖动：Down 记录原位置，Move 按指针位移移动（磁吸），Up 落盘。
    pub fn move_drag(&mut self, idx: usize, d: &mut Drag) {
        match d.phase {
            Phase::Down => {
                let Some(z) = self.active_zones().get(idx).copied() else { return };
                self.selected_zone = idx;
                self.drag = Some(ZoneDrag { zone: idx, kind: DragKind::Move, orig: z });
            }
            Phase::Move => {
                let Some(drag) = self.drag else { return };
                if drag.zone != idx || drag.kind != DragKind::Move { return; }
                let nx = drag.orig.x + d.dx / WORK_W;
                let ny = drag.orig.y + d.dy / WORK_H;
                self.config.active_layout_mut().move_zone(idx, nx, ny, true);
            }
            Phase::Up => self.finish_drag(idx, DragKind::Move, d),
        }
    }

    /// 右下角手柄缩放：左上角不动，右/下边缘磁吸。
    pub fn resize_drag(&mut self, idx: usize, d: &mut Drag) {
        match d.phase {
            Phase::Down => {
                let Some(z) = self.active_zones().get(idx).copied() else { return };
                self.selected_zone = idx;
                self.drag = Some(ZoneDrag { zone: idx, kind: DragKind::Resize, orig: z });
            }
            Phase::Move => {
                let Some(drag) = self.drag else { return };
                if drag.zone != idx || drag.kind != DragKind::Resize { return; }
                let nw = drag.orig.w + d.dx / WORK_W;
                let nh = drag.orig.h + d.dy / WORK_H;
                self.config.active_layout_mut().resize_zone(idx, nw, nh, true);
            }
            Phase::Up => self.finish_drag(idx, DragKind::Resize, d),
        }
    }

    fn finish_drag(&mut self, idx: usize, kind: DragKind, d: &Drag) {
        let Some(drag) = self.drag else { return };
        if drag.zone != idx || drag.kind != kind { return; }
        self.drag = None;
        if d.cancelled() {
            // 取消（Esc 或失焦）时恢复拖动前的矩形。
            if let Some(z) = self.config.active_layout_mut().zones.get_mut(idx) { *z = drag.orig; }
            return;
        }
        self.persist();
    }

    /// 切换布局的左右键（键盘）与 Tab 选择区域：焦点不在文本输入时生效。
    pub fn cycle_zone(&mut self, delta: isize) {
        let n = self.active_zones().len();
        if n == 0 { return; }
        let cur = self.selected_zone.min(n - 1) as isize;
        self.selected_zone = (cur + delta).rem_euclid(n as isize) as usize;
    }
}

/// 主窗口 poll：定期同步吸附结果与权限状态（有变化才重绘，空闲时不画帧）。
pub fn main_poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    if s.headless { return false; }
    let mut changed = false;
    let latest = s.engine.result();
    if latest.seq != s.status.seq { s.status = latest; changed = true; }
    let trusted = native::is_trusted();
    if trusted != s.permission_trusted {
        s.permission_trusted = trusted;
        changed = true;
        if trusted {
            // 刚授权成功时清掉之前的失败提示，避免误导。
            if !s.status.ok && s.status.message.contains("辅助功能") {
                s.status = ResultInfo::default();
            }
        }
    }
    tx.wake_after(Duration::from_millis(700));
    changed
}
