//! 主窗口状态与界面动作（策略管理 / 全屏编辑入口 / 权限 / 快捷键回调）。
//! 主窗口不再提供画布拖拽式区域编辑，所有布局编辑都在桌面全屏蒙版编辑器里完成。

use std::sync::Arc;
use std::time::Duration;

use rune::{GlobalShortcutEvent, ShortcutPhase, TextEdit, Tx};

use crate::engine::{BeginOutcome, Engine, ResultInfo};
use crate::i18n::{ALL_LANGS, Key, Lang, tf, tr};
use crate::model::{Config, Zone, display_name};
use crate::native;
use crate::store;

pub struct State {
    pub engine: Arc<Engine>,
    pub config: Config,
    /// 当前界面语言（由 config.language 解析，切换语言后立即生效）。
    pub lang: Lang,
    pub name_edit: TextEdit,
    pub permission_trusted: bool,
    /// 非空表示一条需要展示的本地提示（保存失败、叠加层不可用等）。
    pub notice: Option<String>,
    pub headless: bool,
    pub status: ResultInfo,
    /// 最近一次同步到的桌面编辑器结果序号。
    pub edit_seq: u64,
    /// 最近一次同步到的 Engine 配置序号（系统栏修改策略后会变化）。
    pub config_seq: u64,
    pub scene: &'static str,
}

impl State {
    pub fn new(engine: Arc<Engine>, headless: bool) -> Self {
        // 无窗口快照用内置默认配置，保证画面稳定可复现；真实运行读取用户配置。
        let config = if headless { Config::default() } else { store::load() };
        let lang = config.lang();
        let mut name_edit = TextEdit::default();
        name_edit.replace_text(display_name(config.active_layout(), lang));
        let trusted = if headless { true } else { native::is_trusted() };
        let status = engine.result();
        let edit_seq = engine.edit_outcome().seq;
        engine.set_config(&config);
        let config_seq = engine.config_seq();
        Self {
            engine, config, lang, name_edit, permission_trusted: trusted,
            notice: None, headless, status, edit_seq, config_seq, scene: "default",
        }
    }

    pub fn apply_scene(&mut self, name: &'static str) {
        self.scene = name;
        match name {
            "focus" => {
                self.config.active = "preset-work".into();
                self.permission_trusted = true;
                let name = display_name(self.config.active_layout(), self.lang);
                self.name_edit.replace_text(name);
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
                self.name_edit.replace_text("写代码 + 查文档");
            }
            "denied" => {
                self.permission_trusted = false;
                let err = tr(self.lang, Key::NativePermissionDenied);
                let message = tf(self.lang, Key::SnapFailed, &[err]);
                self.status = ResultInfo { seq: 999, ok: false, message };
            }
            "disabled" => {
                self.config.enabled = false;
            }
            "snapped" => {
                let layout = display_name(&self.config.layouts[0], self.lang);
                let message = tf(self.lang, Key::Snapped, &["Safari", &layout, "2"]);
                self.status = ResultInfo { seq: 999, ok: true, message };
            }
            "failed" => {
                let message = tr(self.lang, Key::SnapFailedNoWindow).into();
                self.status = ResultInfo { seq: 999, ok: false, message };
            }
            _ => {}
        }
    }

    /// 切换界面语言：立即刷新当前窗口、系统栏菜单和叠加层，并保存配置。
    pub fn set_language(&mut self, id: &str) {
        if self.config.language == id { return; }
        self.config.language = id.to_string();
        self.lang = self.config.lang();
        let name = display_name(self.config.active_layout(), self.lang);
        self.name_edit.replace_text(name);
        self.persist();
    }

    pub fn persist(&mut self) {
        self.engine.set_config(&self.config);
        self.config_seq = self.engine.config_seq();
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
            BeginOutcome::Disabled => { self.notice = Some(tr(self.lang, Key::NoticeDisabled).into()); }
            BeginOutcome::AlreadyActive => {}
            BeginOutcome::Unavailable => { self.notice = Some(tr(self.lang, Key::NoticeNoOverlay).into()); }
        }
        if !self.headless { self.permission_trusted = native::is_trusted(); }
    }

    // ----- 策略列表 -----

    pub fn select_layout(&mut self, idx: usize) {
        let Some(layout) = self.config.layouts.get(idx) else { return };
        if self.config.active == layout.id { return; }
        self.engine.cancel();
        self.config.active = layout.id.clone();
        let name = display_name(layout, self.lang);
        self.name_edit.replace_text(name);
        self.persist();
    }

    pub fn rename_layout(&mut self) {
        let name = self.name_edit.text.trim().to_string();
        let name = if name.is_empty() { tr(self.lang, Key::UntitledLayout).to_string() } else { name };
        if self.config.active_layout().name == name { return; }
        self.config.active_layout_mut().name = name;
        self.persist();
    }

    /// 「新建策略」：新增一套从整块工作区开始的策略，并直接进入桌面全屏蒙版编辑。
    pub fn new_layout_on_desktop(&mut self) {
        self.engine.cancel();
        self.config.new_blank_layout(self.lang);
        let name = display_name(self.config.active_layout(), self.lang);
        self.name_edit.replace_text(name);
        self.persist();
        self.edit_on_desktop();
    }

    /// 「全屏编辑」：在当前桌面的半透明蒙版上用分割线直接调整当前策略。
    pub fn edit_on_desktop(&mut self) {
        match self.engine.begin_edit(&self.config) {
            BeginOutcome::Shown => { self.notice = None; }
            BeginOutcome::Unavailable => {
                self.notice = Some(tr(self.lang, Key::NoticeNoDesktopOverlay).into());
            }
            BeginOutcome::Disabled | BeginOutcome::AlreadyActive => {}
        }
    }

    pub fn delete_layout(&mut self) {
        if self.config.layouts.len() <= 1 { return; }
        self.engine.cancel();
        if self.config.remove_active() {
            let name = display_name(self.config.active_layout(), self.lang);
            self.name_edit.replace_text(name);
            self.persist();
        }
    }

    pub fn reset_defaults(&mut self) {
        self.engine.cancel();
        self.config.reset_presets();
        let name = display_name(self.config.active_layout(), self.lang);
        self.name_edit.replace_text(name);
        self.persist();
    }

    }

/// 主窗口 poll：定期同步吸附结果、桌面编辑器结果与权限状态（有变化才重绘，空闲时不画帧）。
pub fn main_poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    if s.headless { return false; }
    let mut changed = false;
    let outcome = s.engine.edit_outcome();
    if outcome.seq != s.edit_seq {
        s.edit_seq = outcome.seq;
        if let Some(layout) = outcome.committed {
            let id = layout.id.clone();
            if let Some(slot) = s.config.layouts.iter_mut().find(|l| l.id == id) {
                *slot = layout;
            } else {
                s.config.layouts.push(layout);
                s.config.active = id;
            }
            let name = display_name(s.config.active_layout(), s.lang);
            s.name_edit.replace_text(name);
            s.engine.set_config(&s.config);
            s.config_seq = s.engine.config_seq();
            s.notice = None;
            changed = true;
        }
        if let Some(err) = outcome.error { s.notice = Some(err); changed = true; }
    }
    // 系统栏菜单直接改了配置（切换策略、开关、开机自启）时，把 Engine 里的最新配置同步回主窗口。
    let seq = s.engine.config_seq();
    if seq != s.config_seq {
        s.config_seq = seq;
        s.config = s.engine.config();
        s.lang = s.config.lang();
        let name = display_name(s.config.active_layout(), s.lang);
        s.name_edit.replace_text(name);
        changed = true;
    }
    let latest = s.engine.result();
    if latest.seq != s.status.seq { s.status = latest; changed = true; }
    let trusted = native::is_trusted();
    if trusted != s.permission_trusted {
        s.permission_trusted = trusted;
        changed = true;
        if trusted {
            // 刚授权成功时清掉之前的失败提示，避免误导。
            let permission_error = ALL_LANGS.iter().any(|&lang| {
                let msg = &s.status.message;
                msg.contains(tr(lang, Key::PermissionName)) || msg.contains(tr(lang, Key::NativePermissionDenied))
            });
            if !s.status.ok && permission_error {
                s.status = ResultInfo::default();
            }
        }
    }
    let interval = if s.engine.is_editing() { 120 } else { 700 };
    tx.wake_after(Duration::from_millis(interval));
    changed
}
