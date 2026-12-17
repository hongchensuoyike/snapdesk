//! 主窗口状态与界面动作（策略管理 / 全屏编辑入口 / 权限 / 快捷键回调）。
//! 主窗口不再提供画布拖拽式区域编辑，所有布局编辑都在桌面全屏蒙版编辑器里完成。

use std::sync::Arc;
use std::time::Duration;

use rune::{GlobalShortcutEvent, ShortcutPhase, TextEdit, Tx};

use crate::engine::{BeginOutcome, Engine, ResultInfo};
use crate::i18n::{ALL_LANGS, Key, Lang, tf, tr};
use crate::model::{Config, Zone, display_name};
use crate::native;
use crate::store::ConfigStore;

pub struct State {
    pub engine: Arc<Engine>,
    /// 共享的配置所有者；主窗口的副本 `config` 只是它的视图快照。
    pub store: Arc<ConfigStore>,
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
    /// 最近一次同步到的 ConfigStore 配置序号（系统栏或桌面编辑器修改后会变化）。
    pub config_seq: u64,
    pub scene: &'static str,
}

impl State {
    pub fn new(engine: Arc<Engine>, headless: bool) -> Self {
        // 配置来自共享的 ConfigStore：无窗口模式的 store 本身是内存默认值（画面可复现），
        // 真实运行是 main 已从磁盘加载好的配置。
        let store = engine.store();
        let config = store.snapshot();
        let lang = config.lang();
        let mut name_edit = TextEdit::default();
        name_edit.replace_text(display_name(config.active_layout(), lang));
        let trusted = if headless { true } else { native::is_trusted() };
        let status = engine.result();
        let edit_seq = engine.edit_outcome().seq;
        let config_seq = store.seq();
        Self {
            engine, store, config, lang, name_edit, permission_trusted: trusted,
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

    /// 把共享 store 的最新快照同步到主窗口视图。
    /// 当前策略换了（例如系统栏、桌面编辑器改了 active）时，名称输入框跟着换成新策略的名字；
    /// 只有确实换了策略或调用方要求（切换语言 / 失败回滚）时才覆盖输入框，避免打断正在输入的名字。
    fn sync_view(&mut self, cfg: Config, refresh_name: bool) {
        let active_changed = cfg.active != self.config.active;
        self.config = cfg;
        self.config_seq = self.store.seq();
        self.lang = self.config.lang();
        if refresh_name || active_changed {
            let name = display_name(self.config.active_layout(), self.lang);
            self.name_edit.replace_text(name);
        }
    }

    /// 把共享 ConfigStore 的最新快照同步回主窗口视图；配置序号没变返回 false（不触发重绘）。
    /// 主窗口 poll 和 ConfigStore 变更订阅（AppHandle::update_if）都走这里。
    pub fn sync_store(&mut self) -> bool {
        if self.store.seq() == self.config_seq { return false; }
        let cfg = self.store.snapshot();
        self.sync_view(cfg, true);
        true
    }

    /// 在共享 ConfigStore 的最新配置上按意图修改一个字段或一块数据，
    /// 不提交主窗口持有的整份副本，避免覆盖系统栏或桌面编辑器的并发修改。
    /// 先落盘再提交；失败时回滚视图并显示提示。
    fn commit(&mut self, f: impl FnOnce(&mut Config), refresh_name: bool) -> bool {
        match self.store.update(f) {
            Ok(cfg) => {
                self.sync_view(cfg, refresh_name);
                if !self.headless { self.notice = None; }
                true
            }
            Err(err) => {
                eprintln!("snapdesk: {err}");
                let snapshot = self.store.snapshot();
                self.sync_view(snapshot, true);
                self.notice = Some(err);
                false
            }
        }
    }

    /// 切换界面语言：立即刷新当前窗口、系统栏菜单和叠加层，并保存配置。
    pub fn set_language(&mut self, id: &str) {
        if self.config.language == id { return; }
        let next = id.to_string();
        self.commit(move |cfg| cfg.language = next, true);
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
        // 与纯修饰键路径（Engine::shortcut_pressed）保持一致：从共享 ConfigStore 读最新配置，
        // 不用主窗口可能滞后一份 poll 周期的视图副本，避免系统栏刚切换策略/暂停后仍按旧值吸附。
        let config = self.store.snapshot();
        let lang = config.lang();
        match self.engine.begin(&config) {
            BeginOutcome::Shown => { self.notice = None; }
            BeginOutcome::Disabled => { self.notice = Some(tr(lang, Key::NoticeDisabled).into()); }
            BeginOutcome::AlreadyActive | BeginOutcome::NotDragging => {}
            BeginOutcome::Unavailable => { self.notice = Some(tr(lang, Key::NoticeNoOverlay).into()); }
        }
        if !self.headless { self.permission_trusted = native::is_trusted(); }
    }

    // ----- 策略列表 -----

    pub fn select_layout(&mut self, idx: usize) {
        let Some(layout) = self.config.layouts.get(idx) else { return };
        let id = layout.id.clone();
        if self.config.active == id { return; }
        self.engine.cancel();
        self.commit(move |cfg| cfg.active = id, true);
    }

    pub fn rename_layout(&mut self) {
        let name = self.name_edit.text.trim().to_string();
        let name = if name.is_empty() { tr(self.lang, Key::UntitledLayout).to_string() } else { name };
        if self.config.active_layout().name == name { return; }
        // 按策略 id 改名：即使期间系统栏把 active 切到了别的策略，也只改用户正在编辑的这一套。
        let id = self.config.active.clone();
        self.commit(move |cfg| {
            if let Some(layout) = cfg.layouts.iter_mut().find(|l| l.id == id) {
                layout.name = name;
            }
        }, false);
    }

    /// 「新建策略」：新增一套从整块工作区开始的策略，并直接进入桌面全屏蒙版编辑。
    pub fn new_layout_on_desktop(&mut self) {
        self.engine.cancel();
        let lang = self.store.lang();
        let created = self.commit(move |cfg| { cfg.new_blank_layout(lang); }, true);
        if created { self.edit_on_desktop(); }
    }

    /// 「全屏编辑」：在当前桌面的半透明蒙版上用分割线直接调整当前策略。
    pub fn edit_on_desktop(&mut self) {
        // 从共享 ConfigStore 读最新配置（系统栏可能刚切了策略或语言）。
        let config = self.store.snapshot();
        let lang = config.lang();
        match self.engine.begin_edit(&config) {
            BeginOutcome::Shown => { self.notice = None; }
            BeginOutcome::Unavailable => {
                self.notice = Some(tr(lang, Key::NoticeNoDesktopOverlay).into());
            }
            BeginOutcome::Disabled | BeginOutcome::AlreadyActive | BeginOutcome::NotDragging => {}
        }
    }

    pub fn delete_layout(&mut self) {
        if self.config.layouts.len() <= 1 { return; }
        self.engine.cancel();
        self.commit(|cfg| { cfg.remove_active(); }, true);
    }

    pub fn reset_defaults(&mut self) {
        self.engine.cancel();
        self.commit(|cfg| cfg.reset_presets(), true);
    }

    }

/// 主窗口 poll：定期同步吸附结果、桌面编辑器结果与权限状态（有变化才重绘，空闲时不画帧）。
pub fn main_poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    if s.headless { return false; }
    let mut changed = false;
    // 桌面编辑器确认的结果：配置本身已经由 edit_confirm 写进 ConfigStore，这里只更新提示。
    let outcome = s.engine.edit_outcome();
    if outcome.seq != s.edit_seq {
        s.edit_seq = outcome.seq;
        if let Some(err) = outcome.error {
            s.notice = Some(err);
            changed = true;
        } else if outcome.committed.is_some() {
            s.notice = None;
            changed = true;
        }
    }
    // 系统栏或桌面编辑器改了配置时，把 ConfigStore 的最新快照同步回主窗口视图。
    if s.sync_store() { changed = true; }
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
