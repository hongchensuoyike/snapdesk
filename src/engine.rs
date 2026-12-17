//! 分屏引擎：全局快捷键触发的叠加层会话、悬停区域追踪、松开吸附。
//!
//! 会话是一个显式状态机：Idle → Active(Drag | Select) → Idle。
//! 主窗口（或 overlay 的 poll）通过 Engine 的方法推进状态；真正的指针/AX 调用在 native 里，
//! 这里只做几何与流程编排。

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{LoginItemStatus, OverlayHandle, Tray, Tx};

use crate::edit::EditState;
use crate::engine_edit::{EditOutcome, EditorSlot};
use crate::i18n::{Key, Lang, tf, tr};
use crate::menubar;
use crate::model::{Config, Layout, Zone, display_name};
use crate::native::{self, SnapOk, TargetWindow};
use crate::overlay_view::{OverlayUiState, OverlayView};

/// 开机自启在系统里的当前状态（供系统栏菜单勾选/提示）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginState {
    Unknown,
    Enabled,
    Disabled,
    NeedsApproval,
    Unavailable,
}

impl LoginState {
    pub fn from_status(status: LoginItemStatus) -> Self {
        match status {
            LoginItemStatus::Enabled => Self::Enabled,
            LoginItemStatus::Disabled => Self::Disabled,
            LoginItemStatus::RequiresApproval => Self::NeedsApproval,
            LoginItemStatus::NotFound | LoginItemStatus::Unsupported => Self::Unavailable,
        }
    }

    pub fn is_on(self) -> bool { matches!(self, Self::Enabled | Self::NeedsApproval) }

    fn code(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Enabled => 1,
            Self::Disabled => 2,
            Self::NeedsApproval => 3,
            Self::Unavailable => 4,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Enabled,
            2 => Self::Disabled,
            3 => Self::NeedsApproval,
            4 => Self::Unavailable,
            _ => Self::Unknown,
        }
    }
}

pub const POLL_INTERVAL: Duration = Duration::from_millis(16);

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
}

#[derive(Clone, Debug)]
enum Mode {
    /// 按下快捷键时鼠标左键已经按着（正在拖动窗口）：等左键松开时吸附。
    Drag,
    /// 没有在拖动窗口：叠加层保持到快捷键松开，按当时指针位置吸附。
    Select,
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
    /// Select 模式在按下快捷键的瞬间记下的目标窗口；Drag 模式为 None（松开鼠标时再找）。
    target: Option<TargetWindow>,
    /// 按下快捷键时指针所在的区域：Select 模式松开时如果指针还在同一个区域，就当作误触取消，
    /// 必须把鼠标移到另一个区域（或从区域外移进来）再松开才会吸附。
    initial_hovered: Option<usize>,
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
    /// Select 模式传按下快捷键时记下的窗口；Drag 模式为 None，改用 pointer 现场查找。
    target: Option<TargetWindow>,
}

pub struct Engine {
    inner: Mutex<Inner>,
    overlays: Mutex<Vec<OverlaySlot>>,
    /// 最近一次同步过来的配置快照：修饰键监听在快捷键回调里直接用它触发 begin。
    config: Mutex<Config>,
    /// 配置每次 set_config 递增，主窗口 poll 用来发现系统栏等外部来源的修改。
    config_seq: AtomicU64,
    /// 系统栏图标与菜单（仅真实运行、安装成功后有值）。
    tray: Mutex<Option<Arc<Tray>>>,
    /// 开机自启的最近一次系统状态。
    login: AtomicU8,
    /// 桌面全屏编辑器：独立的交互式叠加层和草稿会话。
    pub(crate) editor_overlays: Mutex<Vec<EditorSlot>>,
    pub(crate) edit: Mutex<Option<EditState>>,
    pub(crate) edit_outcome: Mutex<EditOutcome>,
}

impl Engine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner { session: Session::Idle, result: ResultInfo::default() }),
            overlays: Mutex::new(Vec::new()),
            config: Mutex::new(Config::default()),
            config_seq: AtomicU64::new(0),
            tray: Mutex::new(None),
            login: AtomicU8::new(LoginState::Unknown.code()),
            editor_overlays: Mutex::new(Vec::new()),
            edit: Mutex::new(None),
            edit_outcome: Mutex::new(EditOutcome::default()),
        })
    }

    /// 主窗口/系统栏每次保存配置时同步一份给 Engine，供快捷键回调读取并刷新系统栏菜单。
    pub fn set_config(&self, config: &Config) {
        if let Ok(mut current) = self.config.lock() { *current = config.clone(); }
        self.config_seq.fetch_add(1, Ordering::SeqCst);
        self.refresh_tray_menu();
    }

    pub fn config(&self) -> Config {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn config_seq(&self) -> u64 { self.config_seq.load(Ordering::SeqCst) }

    /// 当前配置解析出的界面语言。
    pub(crate) fn lang(&self) -> Lang {
        self.config.lock().map(|c| c.lang()).unwrap_or_default()
    }

    pub fn attach_tray(&self, tray: Arc<Tray>) {
        if let Ok(mut slot) = self.tray.lock() { *slot = Some(tray); }
        self.refresh_tray_menu();
    }

    pub fn refresh_tray_menu(&self) {
        let Some(tray) = self.tray.lock().ok().and_then(|slot| slot.clone()) else { return };
        let items = menubar::menu_items(&self.config(), self.login_state());
        tray.set_menu(items);
    }

    pub fn login_state(&self) -> LoginState {
        LoginState::from_code(self.login.load(Ordering::SeqCst))
    }

    pub fn set_login_state(&self, state: LoginState) {
        self.login.store(state.code(), Ordering::SeqCst);
        self.refresh_tray_menu();
    }

    /// 全局快捷键按下（纯修饰键监听或 Rune 快捷键回调的共同入口）。
    pub fn shortcut_pressed(self: &Arc<Self>) {
        let config = self.config.lock().map(|c| c.clone()).unwrap_or_default();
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
    fn present(self: &Arc<Self>) {
        let handles: Vec<(usize, OverlayHandle<OverlayUiState>)> = match self.overlays.lock() {
            Ok(list) => list.iter().map(|s| (s.info.index, s.handle.clone())).collect(),
            Err(_) => return,
        };
        for (index, handle) in handles {
            let snapshot = self.snapshot(index);
            handle.update(move |ui, _tx| { ui.view = snapshot; });
            handle.show();
        }
    }

    fn snapshot(&self, index: usize) -> OverlayView {
        let Ok(inner) = self.inner.lock() else { return OverlayView::default() };
        let Session::Active(a) = &inner.session else { return OverlayView::default() };
        let Some(info) = self.info(index) else { return OverlayView::default() };
        let chrome = a.display == index;
        let (hovered, hint_key) = match &a.mode {
            Mode::Drag => (chrome.then_some(a.hovered).flatten(), chrome.then_some(Key::OverlayHintDrag)),
            Mode::Select => (chrome.then_some(a.hovered).flatten(), chrome.then_some(Key::OverlayHintSelect)),
        };
        OverlayView {
            visible: true,
            layout_name: display_name(&a.layout, a.lang),
            lang: a.lang,
            zones: a.layout.zones.clone(),
            hovered,
            work: info.work,
            hint: hint_key.map(|k| tr(a.lang, k).to_string()).unwrap_or_default(),
            warning: if chrome { a.warning.clone() } else { None },
            hotkey: a.hotkey.clone(),
        }
    }

    /// 快捷键按下：开始一次 Drag 或 Select 会话。未授权时仍显示叠加层与警告，并弹出系统授权提示。
    pub fn begin(self: &Arc<Self>, config: &Config) -> BeginOutcome {
        if self.is_editing() { return BeginOutcome::AlreadyActive; }
        if !config.enabled { return BeginOutcome::Disabled; }
        let infos = self.infos();
        if infos.is_empty() { return BeginOutcome::Unavailable; }
        let lang = config.lang();
        let pointer = native::pointer_top_left();
        let down = native::left_mouse_down();
        let trusted = native::is_trusted();
        let warning = if trusted { None } else {
            let _ = native::prompt_trust();
            Some(tr(lang, Key::OverlayWarningPermission).to_string())
        };
        let display = display_at(&infos, pointer);
        let layout = config.active_layout().clone();
        let hovered = hover_at(&layout, &infos[display], pointer);
        // 没在拖窗口时，目标窗口是按下快捷键瞬间指针下的那个（随后指针要移到区域上，窗口早已不在指针下）。
        let target = if down { None } else { native::target_at(pointer, lang) };
        {
            let Ok(mut inner) = self.inner.lock() else { return BeginOutcome::Unavailable };
            if matches!(inner.session, Session::Active(_)) { return BeginOutcome::AlreadyActive; }
            inner.session = Session::Active(Active {
                mode: if down { Mode::Drag } else { Mode::Select },
                layout, lang, hotkey: config.hotkey.clone(), display, pointer, hovered, warning, target,
                initial_hovered: hovered,
            });
        }
        self.present();
        BeginOutcome::Shown
    }

    /// 快捷键松开：Select 会话立即吸附；Drag 会话忽略（以鼠标松开为准）。
    pub fn release_hotkey(&self) {
        let infos = self.infos();
        let (request, cancel) = {
            let Ok(mut inner) = self.inner.lock() else { return };
            let is_select = matches!(&inner.session, Session::Active(a) if matches!(a.mode, Mode::Select));
            if !is_select { return; }
            let pointer = native::pointer_top_left();
            let down = native::left_mouse_down();
            let Session::Active(mut a) = std::mem::replace(&mut inner.session, Session::Idle) else { return };
            let display = display_at(&infos, pointer);
            a.display = display;
            a.pointer = pointer;
            a.hovered = infos.get(display).and_then(|info| hover_at(&a.layout, info, pointer));
            if down {
                // 快捷键按住期间用户又按下了鼠标（开始拖窗口）：改成等鼠标松开再吸附，目标改为松开时现场查找。
                a.mode = Mode::Drag;
                a.target = None;
                inner.session = Session::Active(a);
                return;
            }
            if let Some(reason) = select_cancel_reason(a.lang, a.target.is_some(), a.hovered, a.initial_hovered) {
                (None, Some(reason))
            } else {
                (Some(SnapRequest { layout: a.layout, lang: a.lang, display, hovered: a.hovered, pointer, target: a.target }), None)
            }
        };
        self.hide_all();
        if let Some(reason) = cancel { self.set_result(false, reason); }
        if let Some(req) = request { self.perform_snap(req); }
    }

    /// 取消当前会话（关闭开关、切换策略时调用）：吸附和桌面编辑器都取消。
    pub fn cancel(&self) {
        self.cancel_snap_only();
        self.edit_cancel();
    }

    /// overlay 的 poll：每 16 ms 推进一次会话并刷新自己那份视图；返回视图是否变化。
    pub fn poll_overlay(&self, ui: &mut OverlayUiState, tx: &mut Tx) -> bool {
        let infos = self.infos();
        let pointer = native::pointer_top_left();
        let down = native::left_mouse_down();
        let mut hide = false;
        let mut keep = false;
        let mut request: Option<SnapRequest> = None;
        {
            let Ok(mut inner) = self.inner.lock() else { return false };
            let Session::Active(a) = &mut inner.session else {
                let snapshot = OverlayView::default();
                let changed = ui.view != snapshot;
                ui.view = snapshot;
                return changed;
            };
            match &mut a.mode {
                Mode::Drag => {
                    let display = display_at(&infos, pointer);
                    a.display = display;
                    a.pointer = pointer;
                    a.hovered = infos.get(display).and_then(|info| hover_at(&a.layout, info, pointer));
                    if !down {
                        request = Some(SnapRequest { layout: a.layout.clone(), lang: a.lang, display, hovered: a.hovered, pointer, target: None });
                        inner.session = Session::Idle;
                        hide = true;
                    } else {
                        keep = true;
                    }
                }
                Mode::Select => {
                    let display = display_at(&infos, pointer);
                    a.display = display;
                    a.pointer = pointer;
                    a.hovered = infos.get(display).and_then(|info| hover_at(&a.layout, info, pointer));
                    keep = true;
                }
            }
        }
        if hide { self.hide_all(); }
        let snapshot = self.snapshot(ui.display);
        let changed = ui.view != snapshot;
        if changed { ui.view = snapshot; }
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
        let result = match &req.target {
            Some(window) => native::snap_target(window, target, lang),
            None => native::snap_under_pointer(req.pointer, target, lang),
        };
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

/// Select 模式松开快捷键时是否应当取消（返回给状态行看的原因）；None 表示可以吸附。
/// 纯修饰键快捷键很容易被顺手按到：松开时指针还在按下时的同一个区域，就当作误触取消；
/// 必须把鼠标移到另一个区域（或从区域外移入某个区域）再松开才吸附。
fn select_cancel_reason(lang: Lang, has_target: bool, hovered: Option<usize>, initial_hovered: Option<usize>) -> Option<String> {
    let key = if !has_target {
        Key::CancelledNoTarget
    } else if hovered.is_none() {
        Key::CancelledNotMovedIn
    } else if hovered == initial_hovered {
        Key::CancelledSameZone
    } else {
        return None;
    };
    Some(tr(lang, key).to_string())
}

fn snap_message(layout_name: &str, zone_idx: usize, target: [f64; 4], ok: &SnapOk, lang: Lang) -> String {
    let off = (ok.actual[0] - target[0]).abs().max((ok.actual[1] - target[1]).abs())
        .max((ok.actual[2] - target[2]).abs()).max((ok.actual[3] - target[3]).abs());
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
    fn select_release_cancels_on_missing_target_gap_or_same_zone() {
        assert_eq!(select_cancel_reason(Lang::ZhHans, false, Some(0), Some(0)), Some("已取消：按下快捷键时指针下没有可吸附的窗口".into()));
        assert_eq!(select_cancel_reason(Lang::ZhHans, true, None, Some(0)), Some("已取消：没有移入任何区域".into()));
        // 松开时还在按下时的同一个区域：当作误触（纯修饰键快捷键必须这样防误触）
        assert_eq!(select_cancel_reason(Lang::ZhHans, true, Some(0), Some(0)), Some("已取消：把鼠标移到另一个区域后再松开".into()));
        // 移到了另一个区域：吸附
        assert_eq!(select_cancel_reason(Lang::ZhHans, true, Some(1), Some(0)), None);
        // 按下时在区域外（例如窗口横跨空白），后来移入某个区域：吸附
        assert_eq!(select_cancel_reason(Lang::ZhHans, true, Some(2), None), None);
        // 按下时在区域 A，松开时移到了区域 B（哪怕 B 是别的区域）也吸附
        assert_eq!(select_cancel_reason(Lang::ZhHans, true, Some(0), Some(1)), None);
    }

    #[test]
    fn config_default_is_ready_to_use() {
        let c = Config::default();
        assert!(c.enabled);
        assert_eq!(c.layouts.len(), 6);
        assert_eq!(c.active_layout().name, "左右对半");
    }
}
