//! 分屏引擎：全局快捷键触发的叠加层会话、悬停区域追踪、松开吸附。
//!
//! 会话是一个显式状态机：Idle → Active(Drag | Armed) → Idle。
//! - 拖动窗口时按住快捷键：立即显示叠加层（Drag），松开鼠标吸附；
//! - 没拖窗口时点按快捷键：松开快捷键后进入 Armed 待拖拽态，低透明、点击穿透地显示区域，
//!   随后直接拖窗口，检测到窗口真的移动后再高亮并松开吸附。
//! 主窗口（或 overlay 的 poll）通过 Engine 的方法推进状态；真正的指针/AX 调用在 native 里，
//! 这里只做几何与流程编排。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{OverlayHandle, Tx};

use crate::engine_edit::EditorHub;
use crate::i18n::{Key, Lang, tf, tr};
use crate::model::{Config, Layout, Zone, display_name};
use crate::native::{self, SnapOk, TargetWindow, rules};
use crate::overlay_view::{OverlayUiState, OverlayView};
use crate::store::ConfigStore;

pub const POLL_INTERVAL: Duration = Duration::from_millis(16);
/// 待拖拽态（Armed）在用户没开始拖窗口时保持多久：约 3 秒，按当前屏幕叠加层的 16 ms 轮询计数。
const ARMED_TIMEOUT_TICKS: u32 = 188;

/// 每块屏幕在引擎里的注册信息。frame 是全局左上原点的屏幕边界（点），
/// work 是叠加层本地坐标里的可用工作区 [x, y, w, h]（点，不含菜单栏和 Dock）。
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub index: usize,
    pub key: String,
    pub frame: [f64; 4],
    pub work: [f32; 4],
    pub scale: f64,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResultInfo {
    pub seq: u64,
    pub ok: bool,
    pub message: String,
}

impl Default for ResultInfo {
    fn default() -> Self {
        Self { seq: 0, ok: true, message: String::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginOutcome {
    Shown,
    Disabled,
    AlreadyActive,
    Unavailable,
    /// 按下快捷键时没有在拖动窗口（左键未按住）：快捷键不生效，不显示叠加层。
    NotDragging,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// 正在拖动窗口：等左键松开时吸附。
    Drag,
    /// 快捷键已松开、等待用户直接拖窗口：低透明显示区域并点击穿透，
    /// 检测到窗口真的移动后才转 Drag。
    Armed,
}

#[derive(Clone, Debug)]
struct Active {
    mode: Mode,
    layout: Layout,
    lang: Lang,
    hotkey: String,
    /// 当前指针所在屏幕（也是显示提示文字与高亮的屏幕）。
    display: usize,
    pointer: (f64, f64),
    hovered: Option<usize>,
    warning: Option<String>,
    /// Armed 模式剩余轮询次数；按住鼠标或单击没拖动时重置计时。
    armed_ticks: u32,
    /// Armed 模式里左键按下瞬间指针下的窗口；对比它的 frame 是否真的移动。
    drag_candidate: Option<TargetWindow>,
}

enum Session {
    Idle,
    Active(Active),
}

struct Inner {
    session: Session,
    result: ResultInfo,
}

struct OverlaySlot {
    info: DisplayInfo,
    handle: OverlayHandle<OverlayUiState>,
}

#[derive(Clone, Debug)]
struct SnapRequest {
    layout: Layout,
    lang: Lang,
    display: usize,
    hovered: Option<usize>,
    pointer: (f64, f64),
}

pub struct Engine {
    inner: Mutex<Inner>,
    overlays: Mutex<Vec<OverlaySlot>>,
    /// 全应用共享的配置所有者：快捷键回调、叠加层和桌面编辑器都从这里读最新快照。
    config: Arc<ConfigStore>,
    /// 桌面全屏编辑器：独立的交互式叠加层、草稿会话和结果回传。
    pub(crate) editor: EditorHub,
}

// 锁约定：任意两把锁都不要嵌套持有；需要多份数据时先克隆再释放上一把锁。
impl Engine {
    /// 只用内存里的默认配置（无窗口测试 / 预览）。
    pub fn new() -> Arc<Self> { Self::with_store(ConfigStore::in_memory(Config::default())) }

    /// 使用共享的 ConfigStore 创建引擎（真实运行由 main 传入已加载磁盘配置的 store）。
    pub fn with_store(config: Arc<ConfigStore>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner { session: Session::Idle, result: ResultInfo::default() }),
            overlays: Mutex::new(Vec::new()),
            config,
            editor: EditorHub::default(),
        })
    }

    pub fn store(&self) -> Arc<ConfigStore> { self.config.clone() }

    pub fn config(&self) -> Config { self.config.snapshot() }

    /// 当前配置解析出的界面语言。
    pub(crate) fn lang(&self) -> Lang { self.config.lang() }

    /// 全局快捷键按下（纯修饰键监听或 Rune 快捷键回调的共同入口）。
    pub fn shortcut_pressed(self: &Arc<Self>) {
        let config = self.config.snapshot();
        let _ = self.begin(&config);
    }

    /// 全局快捷键松开。
    pub fn shortcut_released(&self) { self.release_hotkey(); }

    pub fn add_overlay(&self, info: DisplayInfo, handle: OverlayHandle<OverlayUiState>) {
        if let Ok(mut list) = self.overlays.lock() {
            list.push(OverlaySlot { info, handle });
        }
    }

    pub fn has_overlays(&self) -> bool {
        self.overlays.lock().map(|l| !l.is_empty()).unwrap_or(false)
    }

    pub(crate) fn infos(&self) -> Vec<DisplayInfo> {
        self.overlays.lock().map(|list| list.iter().map(|s| s.info.clone()).collect()).unwrap_or_default()
    }

    pub(crate) fn info(&self, index: usize) -> Option<DisplayInfo> {
        self.overlays.lock().ok()?.iter().find(|s| s.info.index == index).map(|s| s.info.clone())
    }

    pub fn result(&self) -> ResultInfo {
        self.inner.lock().map(|i| i.result.clone()).unwrap_or_default()
    }

    pub fn is_active(&self) -> bool {
        self.inner.lock().map(|i| matches!(i.session, Session::Active(_))).unwrap_or(false)
    }

    fn set_result(&self, ok: bool, message: String) {
        if let Ok(mut inner) = self.inner.lock() {
            let seq = inner.result.seq.wrapping_add(1);
            inner.result = ResultInfo { seq, ok, message };
        }
    }

    /// 把非吸附类错误（例如系统栏写配置失败）放到主窗口状态行展示。
    pub(crate) fn report_error(&self, message: String) { self.set_result(false, message); }

    pub(crate) fn hide_all(&self) {
        if let Ok(list) = self.overlays.lock() {
            for slot in list.iter() { slot.handle.hide(); }
        }
    }

    /// 只取消吸附会话并收起吸附叠加层，不影响桌面编辑器。
    pub(crate) fn cancel_snap_only(&self) {
        let was_active = {
            let Ok(mut inner) = self.inner.lock() else { return };
            let was = matches!(inner.session, Session::Active(_));
            inner.session = Session::Idle;
            was
        };
        if was_active { self.hide_all(); }
    }

    /// 把当前会话快照推给每个 overlay 并显示它们（在显示前先 update，避免第一帧是空的）。
    /// 显示后再次强制设置 ignoresMouseEvents=true，确保低透明预览态下鼠标永远穿透到下面的窗口。
    fn present(&self) {
        let handles: Vec<(usize, OverlayHandle<OverlayUiState>)> = match self.overlays.lock() {
            Ok(list) => list.iter().map(|s| (s.info.index, s.handle.clone())).collect(),
            Err(_) => return,
        };
        for (index, handle) in handles {
            let snapshot = self.snapshot(index);
            handle.update(move |ui, _tx| { ui.view = snapshot; });
            handle.show();
            if let Some(number) = handle.window_number() {
                native::force_click_through(number);
            }
        }
    }

    /// 由一份已锁定的会话快照生成某块屏幕的叠加层视图（纯数据转换，不碰锁和原生状态）。
    fn view_snapshot(info: &DisplayInfo, a: &Active, index: usize) -> OverlayView {
        let chrome = a.display == index;
        let armed = matches!(a.mode, Mode::Armed);
        let hint_key = if armed { Key::OverlayHintArmed } else { Key::OverlayHintDrag };
        OverlayView {
            visible: true,
            layout_name: display_name(&a.layout, a.lang),
            lang: a.lang,
            zones: a.layout.zones.clone(),
            hovered: chrome.then_some(a.hovered).flatten(),
            armed,
            work: info.work,
            hint: if chrome { tr(a.lang, hint_key).to_string() } else { String::new() },
            warning: if chrome { a.warning.clone() } else { None },
            hotkey: a.hotkey.clone(),
        }
    }

    /// 某块屏幕当前的叠加层视图。先取屏幕信息（overlays 锁）再读会话（inner 锁），两把锁不嵌套持有。
    fn snapshot(&self, index: usize) -> OverlayView {
        let Some(info) = self.info(index) else { return OverlayView::default() };
        let Ok(inner) = self.inner.lock() else { return OverlayView::default() };
        let Session::Active(a) = &inner.session else { return OverlayView::default() };
        Self::view_snapshot(&info, a, index)
    }

    /// 组装一次 Active 会话所需的环境信息：默认配置、屏幕、语言、权限警告。
    fn build_active(config: &Config, infos: &[DisplayInfo], mode: Mode) -> Option<Active> {
        if infos.is_empty() { return None; }
        let lang = config.lang();
        let pointer = native::pointer_top_left();
        let trusted = native::is_trusted();
        let warning = if trusted { None } else {
            let _ = native::prompt_trust();
            Some(tr(lang, Key::OverlayWarningPermission).to_string())
        };
        let display = display_at(infos, pointer);
        let layout = config.active_layout().clone();
        let hovered = hover_at(&layout, &infos[display], pointer);
        Some(Active {
            mode, layout, lang, hotkey: config.hotkey.clone(), display, pointer, hovered, warning,
            armed_ticks: ARMED_TIMEOUT_TICKS, drag_candidate: None,
        })
    }

    /// 快捷键按下：只有正在拖动窗口（左键按住）时才立即显示吸附叠加层并开始 Drag 会话。
    /// 没有拖动窗口时不显示任何东西，等快捷键松开时再进入 Armed 待拖拽态显示预览。
    pub fn begin(self: &Arc<Self>, config: &Config) -> BeginOutcome {
        if self.is_editing() { return BeginOutcome::AlreadyActive; }
        if !config.enabled { return BeginOutcome::Disabled; }
        if !native::left_mouse_down() { return BeginOutcome::NotDragging; }
        let infos = self.infos();
        if infos.is_empty() { return BeginOutcome::Unavailable; }
        let Some(active) = Self::build_active(config, &infos, Mode::Drag) else {
            return BeginOutcome::Unavailable;
        };
        {
            let Ok(mut inner) = self.inner.lock() else { return BeginOutcome::Unavailable };
            if matches!(inner.session, Session::Active(_)) { return BeginOutcome::AlreadyActive; }
            inner.session = Session::Active(active);
        }
        self.present();
        BeginOutcome::Shown
    }

    /// 快捷键松开：Drag 会话忽略（以鼠标松开为准）；空闲时进入 Armed 待拖拽态，
    /// 低透明、点击穿透地显示区域，等用户松开快捷键后直接拖窗口。
    pub fn release_hotkey(&self) {
        if self.is_editing() { return; }
        let config = self.config.snapshot();
        if !config.enabled { return; }
        let infos = self.infos();
        if infos.is_empty() { return; }
        {
            let Ok(mut inner) = self.inner.lock() else { return };
            if matches!(inner.session, Session::Active(_)) { return; }
            let Some(active) = Self::build_active(&config, &infos, Mode::Armed) else { return };
            inner.session = Session::Active(active);
        }
        self.present();
    }

    /// 取消当前会话（关闭开关、切换策略时调用）：吸附和桌面编辑器都取消。
    pub fn cancel(&self) {
        self.cancel_snap_only();
        self.edit_cancel();
    }

    /// overlay 的 poll：每 16 ms 推进一次会话并刷新自己那份视图；返回视图是否变化。
    /// 推进状态和生成视图在同一次加锁里完成，锁外只做隐藏、唤醒和吸附调用。
    pub fn poll_overlay(&self, ui: &mut OverlayUiState, tx: &mut Tx) -> bool {
        let infos = self.infos();
        let pointer = native::pointer_top_left();
        let down = native::left_mouse_down();
        let mut hide = false;
        let mut keep = false;
        let mut request: Option<SnapRequest> = None;
        let snapshot = {
            let Ok(mut inner) = self.inner.lock() else { return false };
            match &mut inner.session {
                Session::Idle => OverlayView::default(),
                Session::Active(a) => {
                    let display = display_at(&infos, pointer);
                    a.display = display;
                    a.pointer = pointer;
                    a.hovered = infos.get(display).and_then(|info| hover_at(&a.layout, info, pointer));
                    // Armed：左键按下时记住指针下的窗口；只有 frame 真的移动了才转 Drag，
                    // 普通点击、选文本、拖滚动条不会误触发吸附。
                    if a.mode == Mode::Armed && down {
                        let dragged = match &a.drag_candidate {
                            None => {
                                a.drag_candidate = native::target_at(pointer, a.lang);
                                false
                            }
                            Some(start) => native::target_at(pointer, a.lang).is_some_and(|now| {
                                rules::window_dragged(start.pid, start.bounds, now.pid, now.bounds)
                            }),
                        };
                        if dragged {
                            a.mode = Mode::Drag;
                            a.drag_candidate = None;
                        }
                    }
                    match a.mode {
                        Mode::Drag => {
                            if !down {
                                request = Some(SnapRequest { layout: a.layout.clone(), lang: a.lang, display, hovered: a.hovered, pointer });
                                inner.session = Session::Idle;
                                hide = true;
                                OverlayView::default()
                            } else {
                                keep = true;
                                infos.get(display).map(|info| Self::view_snapshot(info, a, ui.display)).unwrap_or_default()
                            }
                        }
                        Mode::Armed => {
                            if !down {
                                if a.drag_candidate.take().is_some() {
                                    // 单击没有拖动：保持待拖拽态并重新计时。
                                    a.armed_ticks = ARMED_TIMEOUT_TICKS;
                                }
                                if ui.display == display {
                                    a.armed_ticks = a.armed_ticks.saturating_sub(1);
                                }
                            }
                            if a.armed_ticks == 0 {
                                inner.session = Session::Idle;
                                hide = true;
                                OverlayView::default()
                            } else {
                                keep = true;
                                infos.get(display).map(|info| Self::view_snapshot(info, a, ui.display)).unwrap_or_default()
                            }
                        }
                    }
                }
            }
        };
        let changed = ui.view != snapshot;
        if changed { ui.view = snapshot; }
        if hide { self.hide_all(); }
        if keep { tx.wake_after(POLL_INTERVAL); }
        if let Some(req) = request { self.perform_snap(req); }
        changed
    }

    fn perform_snap(&self, req: SnapRequest) {
        let lang = req.lang;
        let Some(info) = self.info(req.display) else {
            self.set_result(false, tr(lang, Key::SnapFailedFindScreen).into());
            return;
        };
        let Some(zone_idx) = req.hovered else {
            self.set_result(false, tr(lang, Key::CancelledNotDragged).into());
            return;
        };
        let Some(zone) = req.layout.zones.get(zone_idx).copied() else {
            self.set_result(false, tr(lang, Key::CancelledZoneMissing).into());
            return;
        };
        let target = zone_target(&info, zone);
        let result = native::snap_under_pointer(req.pointer, target, lang);
        match result {
            Ok(ok) => {
                let name = display_name(&req.layout, lang);
                let message = snap_message(&name, zone_idx, target, &ok, lang);
                self.set_result(true, message);
            }
            Err(err) => self.set_result(false, tf(lang, Key::SnapFailed, &[&err])),
        }
    }
}

fn snap_message(layout_name: &str, zone_idx: usize, target: [f64; 4], ok: &SnapOk, lang: Lang) -> String {
    let off = native::rules::frame_offset(ok.actual, target);
    let zone = (zone_idx + 1).to_string();
    if off > 3.0 {
        let w = format!("{:.0}", ok.actual[2]);
        let h = format!("{:.0}", ok.actual[3]);
        tf(lang, Key::SnappedClamped, &[&ok.app, layout_name, &zone, &w, &h])
    } else {
        tf(lang, Key::Snapped, &[&ok.app, layout_name, &zone])
    }
}

/// 区域在全局左上原点坐标里的目标 frame（点）。
pub fn zone_target(info: &DisplayInfo, zone: Zone) -> [f64; 4] {
    let [wx, wy, ww, wh] = info.work;
    [
        info.frame[0] + f64::from(wx + zone.x * ww),
        info.frame[1] + f64::from(wy + zone.y * wh),
        f64::from(zone.w * ww),
        f64::from(zone.h * wh),
    ]
}

/// 指针所在的屏幕：命中某块屏幕的 frame 就返回它的下标，否则退回主屏/第一块屏。
pub fn display_at(infos: &[DisplayInfo], pointer: (f64, f64)) -> usize {
    infos.iter().find(|i| {
        let [x, y, w, h] = i.frame;
        pointer.0 >= x && pointer.0 < x + w && pointer.1 >= y && pointer.1 < y + h
    }).map(|i| i.index)
        .or_else(|| infos.iter().find(|i| i.primary).map(|i| i.index))
        .or_else(|| infos.first().map(|i| i.index))
        .unwrap_or(0)
}

/// 指针（全局左上原点，点）落在哪个区域。
pub fn hover_at(layout: &Layout, info: &DisplayInfo, pointer: (f64, f64)) -> Option<usize> {
    let [wx, wy, ww, wh] = info.work;
    let lx = pointer.0 - info.frame[0];
    let ly = pointer.1 - info.frame[1];
    let nx = (lx as f32 - wx) / ww.max(1.0);
    let ny = (ly as f32 - wy) / wh.max(1.0);
    layout.hit_zone(nx, ny)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Config, preset_layouts};

    fn info(index: usize, frame: [f64; 4], work: [f32; 4], primary: bool) -> DisplayInfo {
        DisplayInfo { index, key: format!("display-{index}"), frame, work, scale: 2.0, primary }
    }

    #[test]
    fn display_at_matches_frames_and_falls_back_to_primary() {
        let infos = vec![info(0, [0.0, 0.0, 1440.0, 900.0], [0.0, 25.0, 1440.0, 845.0], true), info(1, [1440.0, 0.0, 1920.0, 1080.0], [0.0, 25.0, 1920.0, 1055.0], false)];
        assert_eq!(display_at(&infos, (100.0, 100.0)), 0);
        assert_eq!(display_at(&infos, (2000.0, 500.0)), 1);
        assert_eq!(display_at(&infos, (-50.0, 10.0)), 0);
    }

    #[test]
    fn hover_at_maps_global_pointer_into_work_area_and_zones() {
        let layout = &preset_layouts()[0]; // 左右对半
        let i = info(0, [100.0, 50.0, 1600.0, 1000.0], [0.0, 25.0, 1600.0, 975.0], true);
        // 工作区左半边
        assert_eq!(hover_at(layout, &i, (100.0 + 400.0, 50.0 + 200.0)), Some(0));
        // 工作区右半边
        assert_eq!(hover_at(layout, &i, (100.0 + 1200.0, 50.0 + 500.0)), Some(1));
        // 菜单栏里（工作区之外）
        assert_eq!(hover_at(layout, &i, (100.0 + 400.0, 50.0 + 10.0)), None);
        // 屏幕外
        assert_eq!(hover_at(layout, &i, (5000.0, 5000.0)), None);
    }

    #[test]
    fn zone_target_combines_screen_origin_work_area_and_zone() {
        let i = info(0, [100.0, 50.0, 1600.0, 1000.0], [0.0, 25.0, 1600.0, 975.0], true);
        let quad = &preset_layouts()[3]; // 四宫格
        let target = zone_target(&i, quad.zones[3]);
        assert_eq!(target, [100.0 + 800.0, 50.0 + 25.0 + 487.5, 800.0, 487.5]);
    }

    #[test]
    fn snap_message_mentions_window_size_when_target_was_clamped() {
        let ok = SnapOk { app: "Safari".into(), actual: [0.0, 25.0, 800.0, 975.0] };
        let target = [0.0, 25.0, 800.0, 975.0];
        assert_eq!(snap_message("左右对半", 0, target, &ok, Lang::ZhHans), "已吸附「Safari」到「左右对半」· 区域 1");
        let clamped = SnapOk { app: "Safari".into(), actual: [0.0, 25.0, 1024.0, 975.0] };
        let msg = snap_message("左大右小", 1, target, &clamped, Lang::ZhHans);
        assert!(msg.contains("1024×975"), "{msg}");
    }

    #[test]
    fn armed_snapshot_is_dimmed_with_its_own_hint() {
        let layout = preset_layouts()[0].clone();
        let i = info(0, [0.0, 0.0, 1440.0, 900.0], [0.0, 25.0, 1440.0, 845.0], true);
        let a = Active {
            mode: Mode::Armed, layout, lang: Lang::ZhHans, hotkey: "ctrl+alt".into(),
            display: 0, pointer: (100.0, 100.0), hovered: Some(0), warning: None,
            armed_ticks: ARMED_TIMEOUT_TICKS, drag_candidate: None,
        };
        let view = Engine::view_snapshot(&i, &a, 0);
        assert!(view.armed);
        assert_eq!(view.hint, tr(Lang::ZhHans, Key::OverlayHintArmed));
        let other = Engine::view_snapshot(&info(1, [1440.0, 0.0, 1920.0, 1080.0], [0.0, 25.0, 1920.0, 1055.0], false), &a, 1);
        assert!(other.armed);
        assert!(other.hint.is_empty());
    }

    #[test]
    fn config_default_is_ready_to_use() {
        let c = Config::default();
        assert!(c.enabled);
        assert_eq!(c.layouts.len(), 6);
        assert_eq!(c.active_layout().name, "左右对半");
    }
}
