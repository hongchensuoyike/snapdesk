//! 引擎的桌面全屏编辑器部分：编辑会话的显示/隐藏、指针/键盘动作、确认保存和结果回传。
//! 与吸附会话互斥：进入编辑会收起吸附叠加层，编辑期间快捷键不再触发吸附。

use std::sync::Arc;

use rune::{OverlayHandle, Tx};

use crate::edit::EditState;
use crate::edit_overlay::{EditorUiState, EditorView};
use crate::engine::{BeginOutcome, DisplayInfo, Engine, POLL_INTERVAL, display_at};
use crate::model::{Config, Layout, display_name};
use crate::native;
use crate::store;

/// 一块屏幕的交互式编辑器叠加层句柄。
pub struct EditorSlot {
    pub info: DisplayInfo,
    pub handle: OverlayHandle<EditorUiState>,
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
        if let Ok(mut list) = self.editor_overlays.lock() {
            list.push(EditorSlot { info, handle });
        }
    }

    pub fn is_editing(&self) -> bool {
        self.edit.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn edit_outcome(&self) -> EditOutcome {
        self.edit_outcome.lock().map(|o| o.clone()).unwrap_or_default()
    }

    fn edit_snapshot(&self, display: usize) -> EditorView {
        let Ok(edit) = self.edit.lock() else { return EditorView::default() };
        let Some(st) = edit.as_ref() else { return EditorView::default() };
        if st.display != display { return EditorView::default(); }
        let lang = self.lang();
        EditorView {
            visible: true,
            name: display_name(&st.layout, lang),
            lang,
            zones: st.layout.zones.clone(),
            work: st.work,
            horizontal: st.horizontal,
            guide: st.guide,
            marquee: st.marquee,
            marquee_zones: st.marquee_zones.clone(),
            can_confirm: st.can_confirm(),
        }
    }

    fn hide_edit_all(&self) {
        if let Ok(list) = self.editor_overlays.lock() {
            for slot in list.iter() {
                slot.handle.release_keys();
                slot.handle.hide();
            }
        }
    }

    /// 把当前草稿快照推给正在编辑的那块屏幕（显示前先 update，避免第一帧空白）。
    fn present_edit(&self) {
        let display = {
            let Ok(edit) = self.edit.lock() else { return };
            let maybe = edit.as_ref().map(|st| st.display);
            match maybe {
                Some(display) => display,
                None => { drop(edit); self.hide_edit_all(); return; }
            }
        };
        let snapshot = self.edit_snapshot(display);
        let handles: Vec<(usize, OverlayHandle<EditorUiState>)> = match self.editor_overlays.lock() {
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
            let Ok(edit) = self.edit.lock() else { return };
            let Some(st) = edit.as_ref() else { return };
            st.display
        };
        let snapshot = self.edit_snapshot(display);
        if let Ok(list) = self.editor_overlays.lock() {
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
        let has_editor = self.editor_overlays.lock()
            .map(|list| list.iter().any(|s| s.info.index == display)).unwrap_or(false);
        if !has_editor { return BeginOutcome::Unavailable; }
        self.cancel_snap_only();
        let layout = config.active_layout().clone();
        let state = EditState::new(display, (info.frame[0], info.frame[1]), info.work, &layout);
        let Ok(mut edit) = self.edit.lock() else { return BeginOutcome::Unavailable };
        *edit = Some(state);
        drop(edit);
        self.present_edit();
        self.push_edit_view();
        BeginOutcome::Shown
    }

    /// 用真实鼠标位置和 Shift 状态刷新跟随指针的分割线预览（编辑叠加层的 poll 每 16 ms 调用）。
    fn poll_editor_pointer(&self) {
        let Ok(mut edit) = self.edit.lock() else { return };
        let Some(st) = edit.as_mut() else { return };
        if st.drag.is_some() { return; }
        let pointer = native::pointer_top_left();
        let shift = native::shift_down();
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
            let Ok(mut edit) = self.edit.lock() else { return false };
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
        if let Ok(mut edit) = self.edit.lock() { *edit = Some(state); }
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
        let was = self.edit.lock().map(|mut e| e.take().is_some()).unwrap_or(false);
        if was { self.hide_edit_all(); }
    }

    /// 确认保存：至少一个区域才生效；在事件回调里直接把新区域写回磁盘配置。
    pub fn edit_confirm(&self) -> bool {
        let layout = {
            let Ok(mut edit) = self.edit.lock() else { return false };
            let Some(st) = edit.as_ref() else { return false };
            if !st.can_confirm() { return false; }
            let layout = st.layout.clone();
            *edit = None;
            layout
        };
        self.hide_edit_all();
        let (saved, error) = save_layout(&layout);
        if let Some(cfg) = saved { self.set_config(&cfg); }
        if let Ok(mut out) = self.edit_outcome.lock() {
            let seq = out.seq.wrapping_add(1);
            *out = EditOutcome { seq, committed: Some(layout), error };
        }
        true
    }
}

/// 把桌面编辑器保存的布局写回配置文件；返回更新后的配置用于同步 Engine 快照。
fn save_layout(layout: &Layout) -> (Option<Config>, Option<String>) {
    let mut cfg = store::load();
    if let Some(slot) = cfg.layouts.iter_mut().find(|l| l.id == layout.id) {
        *slot = layout.clone();
    } else {
        cfg.layouts.push(layout.clone());
        cfg.active = layout.id.clone();
    }
    cfg.normalize();
    match store::save(&cfg) {
        Ok(()) => (Some(cfg), None),
        Err(err) => (Some(cfg), Some(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;

    #[test]
    fn edit_snapshot_includes_guide_and_marquee_state() {
        let engine = Engine::new();
        let cfg = Config::default();
        engine.start_edit_for_test(0, (0.0, 0.0), [0.0, 0.0, 1000.0, 800.0], &cfg);
        {
            let mut edit = engine.edit.lock().unwrap();
            let st = edit.as_mut().unwrap();
            st.pointer_hover([0.0, 0.0, 1000.0, 800.0], 300.0, 400.0, false);
        }
        let snap = engine.edit_snapshot(0);
        assert!(snap.visible);
        let g = snap.guide.expect("guide");
        assert_eq!(g.axis, crate::model::Axis::Vertical);
        assert_eq!(snap.zones.len(), preset_layouts()[0].zones.len());
    }
}
