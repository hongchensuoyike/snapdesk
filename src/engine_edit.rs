//! 引擎的桌面全屏编辑器部分：编辑会话的显示/隐藏、指针/键盘动作、确认保存和结果回传。
//! 与吸附会话互斥：进入编辑会收起吸附叠加层，编辑期间快捷键不再触发吸附。

use std::sync::{Arc, Mutex};

use rune::{OverlayHandle, Tx};

use crate::edit::EditState;
use crate::edit_overlay::{EditorUiState, EditorView};
use crate::engine::{BeginOutcome, DisplayInfo, Engine, POLL_INTERVAL, display_at};
use crate::model::{Config, Layout, display_name};
use crate::native;

/// 一块屏幕的交互式编辑器叠加层句柄。
pub struct EditorSlot {
    pub info: DisplayInfo,
    pub handle: OverlayHandle<EditorUiState>,
}

/// 桌面编辑器的三块互不嵌套持有的状态：启动时注册的叠加层句柄、当前草稿、最近一次确认结果。
#[derive(Default)]
pub(crate) struct EditorHub {
    pub(crate) overlays: Mutex<Vec<EditorSlot>>,
    pub(crate) state: Mutex<Option<EditState>>,
    pub(crate) outcome: Mutex<EditOutcome>,
}

/// 桌面编辑器确认保存后的结果，由主窗口 poll 同步到内存配置（磁盘保存已在确认事件里完成）。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EditOutcome {
    pub seq: u64,
    pub committed: Option<Layout>,
    pub error: Option<String>,
}

impl Engine {
    pub fn add_editor_overlay(&self, info: DisplayInfo, handle: OverlayHandle<EditorUiState>) {
        if let Ok(mut list) = self.editor.overlays.lock() {
            list.push(EditorSlot { info, handle });
        }
    }

    pub fn is_editing(&self) -> bool {
        self.editor.state.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn edit_outcome(&self) -> EditOutcome {
        self.editor.outcome.lock().map(|o| o.clone()).unwrap_or_default()
    }

    /// 编辑草稿的视图快照。先在 state 锁里克隆草稿字段并释放锁，再读配置语言（config 锁），
    /// 避免 state → store 两把锁嵌套持有。
    fn edit_snapshot(&self, display: usize) -> EditorView {
        let draft = {
            let Ok(edit) = self.editor.state.lock() else { return EditorView::default() };
            let Some(st) = edit.as_ref() else { return EditorView::default() };
            if st.display != display { return EditorView::default(); }
            (st.layout.clone(), st.work, st.horizontal, st.guide, st.marquee, st.marquee_zones.clone(), st.can_confirm())
        };
        let (layout, work, horizontal, guide, marquee, marquee_zones, can_confirm) = draft;
        let lang = self.lang();
        EditorView {
            visible: true,
            name: display_name(&layout, lang),
            lang,
            zones: layout.zones,
            work,
            horizontal,
            guide,
            marquee,
            marquee_zones,
            can_confirm,
        }
    }

    fn hide_edit_all(&self) {
        if let Ok(list) = self.editor.overlays.lock() {
            for slot in list.iter() {
                slot.handle.release_keys();
                slot.handle.hide();
            }
        }
    }

    /// 把当前草稿快照推给正在编辑的那块屏幕（显示前先 update，避免第一帧空白）。
    fn present_edit(&self) {
        let display = {
            let Ok(edit) = self.editor.state.lock() else { return };
            let maybe = edit.as_ref().map(|st| st.display);
            match maybe {
                Some(display) => display,
                None => { drop(edit); self.hide_edit_all(); return; }
            }
        };
        let snapshot = self.edit_snapshot(display);
        let handles: Vec<(usize, OverlayHandle<EditorUiState>)> = match self.editor.overlays.lock() {
            Ok(list) => list.iter().map(|s| (s.info.index, s.handle.clone())).collect(),
            Err(_) => return,
        };
        for (index, handle) in handles {
            if index == display {
                let snap = snapshot.clone();
                handle.update(move |ui, _| { ui.view = snap; });
                handle.show();
                handle.request_keys();
            } else {
                handle.hide();
            }
        }
    }

    fn push_edit_view(&self) {
        let display = {
            let Ok(edit) = self.editor.state.lock() else { return };
            let Some(st) = edit.as_ref() else { return };
            st.display
        };
        let snapshot = self.edit_snapshot(display);
        if let Ok(list) = self.editor.overlays.lock() {
            for slot in list.iter() {
                if slot.info.index == display {
                    let snap = snapshot.clone();
                    slot.handle.update(move |ui, _| { ui.view = snap; });
                }
            }
        }
    }

    /// 打开桌面全屏编辑器：载入当前策略的区域作为草稿。
    pub fn begin_edit(self: &Arc<Self>, config: &Config) -> BeginOutcome {
        if self.is_editing() { return BeginOutcome::AlreadyActive; }
        let infos = self.infos();
        if infos.is_empty() { return BeginOutcome::Unavailable; }
        let pointer = native::pointer_top_left();
        let display = display_at(&infos, pointer);
        let Some(info) = infos.iter().find(|i| i.index == display) else { return BeginOutcome::Unavailable };
        let has_editor = self.editor.overlays.lock()
            .map(|list| list.iter().any(|s| s.info.index == display)).unwrap_or(false);
        if !has_editor { return BeginOutcome::Unavailable; }
        self.cancel_snap_only();
        let layout = config.active_layout().clone();
        let state = EditState::new(display, (info.frame[0], info.frame[1]), info.work, &layout);
        let Ok(mut edit) = self.editor.state.lock() else { return BeginOutcome::Unavailable };
        *edit = Some(state);
        drop(edit);
        self.present_edit();
        self.push_edit_view();
        BeginOutcome::Shown
    }

    /// 用真实鼠标位置和 Shift 状态刷新跟随指针的分割线预览（编辑叠加层的 poll 每 16 ms 调用）。
    /// 原生状态在加锁前读取，锁里只做纯几何计算。
    fn poll_editor_pointer(&self) {
        let pointer = native::pointer_top_left();
        let shift = native::shift_down();
        let Ok(mut edit) = self.editor.state.lock() else { return };
        let Some(st) = edit.as_mut() else { return };
        if st.drag.is_some() { return; }
        let x = (pointer.0 - st.origin.0) as f32;
        let y = (pointer.1 - st.origin.1) as f32;
        let work = st.work;
        st.pointer_hover(work, x, y, shift);
    }

    pub fn poll_edit_overlay(&self, ui: &mut EditorUiState, tx: &mut Tx) -> bool {
        self.poll_editor_pointer();
        let snapshot = self.edit_snapshot(ui.display);
        let changed = ui.view != snapshot;
        if changed { ui.view = snapshot; }
        if self.is_editing() { tx.wake_after(POLL_INTERVAL); }
        changed
    }

    fn with_edit(&self, f: impl FnOnce(&mut EditState, [f32; 4]) -> bool) -> bool {
        let changed = {
            let Ok(mut edit) = self.editor.state.lock() else { return false };
            match edit.as_mut() {
                Some(st) => { let work = st.work; f(st, work) }
                None => false,
            }
        };
        if changed { self.push_edit_view(); }
        changed
    }

    /// 测试辅助：不依赖真实叠加层句柄，直接装好一个编辑器会话。
    #[cfg(test)]
    pub(crate) fn start_edit_for_test(&self, display: usize, origin: (f64, f64), work: [f32; 4], config: &Config) {
        let state = EditState::new(display, origin, work, config.active_layout());
        if let Ok(mut edit) = self.editor.state.lock() { *edit = Some(state); }
    }

    pub fn edit_down(&self, x: f32, y: f32) {
        self.with_edit(|st, work| st.pointer_down(work, x, y));
    }

    pub fn edit_move(&self, x: f32, y: f32) {
        self.with_edit(|st, work| st.pointer_move(work, x, y));
    }

    pub fn edit_up(&self, x: f32, y: f32, cancelled: bool) {
        let shift = native::shift_down();
        self.with_edit(|st, work| st.pointer_up(work, x, y, cancelled, shift));
    }

    pub fn edit_cancel(&self) {
        let was = self.editor.state.lock().map(|mut e| e.take().is_some()).unwrap_or(false);
        if was { self.hide_edit_all(); }
    }

    /// 确认保存：至少一个区域才生效；通过共享 ConfigStore 先落盘再提交内存。
    /// 写盘失败时配置保持原样，只把错误放进 outcome 交给主窗口提示。
    pub fn edit_confirm(&self) -> bool {
        let layout = {
            let Ok(mut edit) = self.editor.state.lock() else { return false };
            let Some(st) = edit.as_ref() else { return false };
            if !st.can_confirm() { return false; }
            let layout = st.layout.clone();
            *edit = None;
            layout
        };
        self.hide_edit_all();
        let saved = self.store().update(|cfg| {
            if let Some(slot) = cfg.layouts.iter_mut().find(|l| l.id == layout.id) {
                *slot = layout.clone();
            } else {
                cfg.layouts.push(layout.clone());
                cfg.active = layout.id.clone();
            }
            cfg.normalize();
        });
        let (committed, error) = match saved {
            Ok(_) => (Some(layout), None),
            Err(err) => (None, Some(err)),
        };
        if let Ok(mut out) = self.editor.outcome.lock() {
            let seq = out.seq.wrapping_add(1);
            *out = EditOutcome { seq, committed, error };
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Axis, preset_layouts};
    use crate::store::ConfigStore;
    use std::fs;
    use std::path::PathBuf;

    fn temp_config_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("snapdesk-edit-{tag}-{}", std::process::id())).join("config.json")
    }

    #[test]
    fn edit_snapshot_includes_guide_and_marquee_state() {
        let engine = Engine::new();
        let cfg = Config::default();
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 0.0, 1000.0, 800.0], &cfg);
        {
            let mut edit = engine.editor.state.lock().unwrap();
            let st = edit.as_mut().unwrap();
            st.pointer_hover([0.0, 0.0, 1000.0, 800.0], 300.0, 400.0, false);
        }
        let snap = engine.edit_snapshot(0);
        assert!(snap.visible);
        let g = snap.guide.expect("guide");
        assert_eq!(g.axis, Axis::Vertical);
        assert_eq!(snap.zones.len(), preset_layouts()[0].zones.len());
    }

    #[test]
    fn edit_confirm_persists_layout_and_publishes_outcome() {
        let path = temp_config_path("confirm-ok");
        let _ = fs::remove_dir_all(path.parent().unwrap());
        let store = ConfigStore::at_path(Config::default(), path.clone());
        let engine = Engine::with_store(store.clone());
        let cfg = store.snapshot();
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 0.0, 1000.0, 800.0], &cfg);
        {
            let mut edit = engine.editor.state.lock().unwrap();
            let st = edit.as_mut().unwrap();
            assert!(st.split_at(0.25, 0.5, Axis::Vertical), "左半区应能在 25% 处切开");
        }
        let seq_before = store.seq();
        assert!(engine.edit_confirm());
        assert!(!engine.is_editing(), "确认后退出编辑会话");
        assert!(store.seq() > seq_before);
        let out = engine.edit_outcome();
        assert_eq!(out.seq, 1);
        assert!(out.error.is_none());
        assert_eq!(out.committed.as_ref().unwrap().zones.len(), 3);
        // 磁盘与共享内存配置都已更新。
        let disk: Config = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(disk.active_layout().zones.len(), 3);
        assert_eq!(store.snapshot().active_layout().zones.len(), 3);
        // 不满足条件（没有草稿）时确认无效。
        assert!(!engine.edit_confirm());
        assert_eq!(engine.edit_outcome().seq, 1);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn edit_confirm_reports_save_failure_without_changing_config() {
        let dir = std::env::temp_dir().join(format!("snapdesk-edit-confirm-fail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // 把父路径换成普通文件，让 config.json 的写盘必然失败。
        fs::write(&dir, b"blocker").unwrap();
        let store = ConfigStore::at_path(Config::default(), dir.join("config.json"));
        let engine = Engine::with_store(store.clone());
        let before = store.snapshot();
        let seq_before = store.seq();
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 0.0, 1000.0, 800.0], &before);
        {
            let mut edit = engine.editor.state.lock().unwrap();
            let st = edit.as_mut().unwrap();
            assert!(st.split_at(0.25, 0.5, Axis::Vertical));
        }
        assert!(engine.edit_confirm());
        assert!(!engine.is_editing(), "写盘失败也要结束编辑会话");
        assert_eq!(store.snapshot(), before, "写盘失败时内存配置保持原样");
        assert_eq!(store.seq(), seq_before);
        let out = engine.edit_outcome();
        assert_eq!(out.seq, 1);
        assert!(out.committed.is_none());
        assert!(out.error.is_some());
        let _ = fs::remove_file(&dir);
    }
}
