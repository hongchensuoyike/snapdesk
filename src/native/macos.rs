//! macOS 原生桥接。所有 unsafe 都集中在这里，并写清 SAFETY 依据。
//!
//! - 辅助功能（ApplicationServices / AXUIElement）：读取并设置其他 App 窗口的位置与大小。
//! - CoreGraphics 窗口列表：按屏幕坐标找到指针下最上层的普通窗口（不依赖录屏权限，
//!   也不需要窗口标题，只需要 owner PID 与 bounds）。
//! - AppKit NSEvent：全局鼠标位置（左下原点，按主屏高度换成左上原点）与左键是否按下。
//!   pressedMouseButtons 和 mouseLocation 不需要辅助功能或输入监控权限。

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{MainThreadMarker, class, msg_send};
use objc2_app_kit::{NSEvent, NSEventMask};
use rune::raw_window_handle::RawWindowHandle;

use crate::i18n::{Key, Lang, tf, tr};
use crate::model::ModifierCombo;

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFAllocatorRef = *const c_void;
type CFIndex = isize;
type AXUIElementRef = *const c_void;
type AXValueRef = *const c_void;
type Boolean = u8;

const UTF8: u32 = 0x0800_0100;
const AX_VALUE_CGPOINT: u32 = 1;
const AX_VALUE_CGSIZE: u32 = 2;
const WINDOW_LIST_ON_SCREEN_ONLY: u32 = 1 << 0;
const WINDOW_LIST_EXCLUDE_DESKTOP: u32 = 1 << 4;
const CF_NUMBER_INT: i64 = 9;
const CF_NUMBER_DOUBLE: i64 = 13;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGPoint { x: f64, y: f64 }

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGSize { width: f64, height: f64 }

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGRect { origin: CGPoint, size: CGSize }

#[repr(C)]
struct CFDictionaryKeyCallBacks {
    version: CFIndex,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
    equal: *const c_void,
    hash: *const c_void,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> Boolean;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> Boolean;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: CFTypeRef) -> i32;
    fn AXUIElementCopyElementAtPosition(application: AXUIElementRef, x: f32, y: f32, element: *mut AXUIElementRef) -> i32;
    fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut i32) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> AXValueRef;
    fn AXValueGetValue(value: AXValueRef, kind: u32, out: *mut c_void) -> bool;
    fn AXValueGetType(value: AXValueRef) -> u32;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> bool;
    fn CFStringCreateWithCString(alloc: CFAllocatorRef, s: *const c_char, encoding: u32) -> CFStringRef;
    fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: CFIndex, encoding: u32) -> bool;
    fn CFArrayGetCount(array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, idx: CFIndex) -> *const c_void;
    fn CFDictionaryCreate(alloc: CFAllocatorRef, keys: *const *const c_void, values: *const *const c_void, count: CFIndex,
        key_callbacks: *const CFDictionaryKeyCallBacks, value_callbacks: *const CFDictionaryKeyCallBacks) -> CFDictionaryRef;
    fn CFDictionaryGetValue(dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
    fn CFLocaleCopyPreferredLanguages() -> CFArrayRef;
    fn CFNumberGetValue(number: CFTypeRef, kind: i64, out: *mut c_void) -> bool;
    static kCFBooleanTrue: CFTypeRef;
    static kCFBooleanFalse: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
    static kCFTypeDictionaryValueCallBacks: CFDictionaryKeyCallBacks;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;
    static kCGWindowOwnerPID: CFStringRef;
    static kCGWindowLayer: CFStringRef;
    static kCGWindowAlpha: CFStringRef;
    static kCGWindowBounds: CFStringRef;
    static kCGWindowOwnerName: CFStringRef;
}

/// 持有一个 +1 的 CoreFoundation 对象，离开作用域自动 CFRelease。
struct Cf(CFTypeRef);

impl Cf {
    fn new(ptr: CFTypeRef) -> Option<Self> { (!ptr.is_null()).then_some(Self(ptr)) }
}

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 这个指针由本模块从 Create/Copy/Retain 获得且只在这里释放一次。
            unsafe { CFRelease(self.0) };
        }
    }
}

fn ax_str(s: &str) -> Cf {
    let c = CString::new(s).unwrap_or_default();
    // SAFETY: c 是以 NUL 结尾的 UTF-8 字符串；UTF8 编码下 CFString 会复制内容。
    let ptr = unsafe { CFStringCreateWithCString(ptr::null(), c.as_ptr(), UTF8) };
    Cf::new(ptr).expect("CFStringCreateWithCString")
}

fn cf_to_string(value: CFTypeRef) -> Option<String> {
    if value.is_null() { return None; }
    // SAFETY: 先确认 CFType 是 CFString，再取 UTF-8 字节；CFGetTypeID 对任意 CF 对象安全。
    unsafe {
        if CFGetTypeID(value) != CFStringGetTypeID() { return None; }
        let s: CFStringRef = value;
        let mut buf = [0i8; 256];
        if !CFStringGetCString(s, buf.as_mut_ptr() as *mut c_char, buf.len() as CFIndex, UTF8) { return None; }
        CStr::from_ptr(buf.as_ptr()).to_str().ok().map(str::to_owned)
    }
}

/// 系统首选语言列表里的第一个语言标签（例如 zh-Hans-CN / en-US）。
/// 读取应用语言设置不需要任何权限，也不会修改系统状态。
pub fn system_language_tag() -> String {
    // SAFETY: CFLocaleCopyPreferredLanguages 返回 +1 的 CFArray，由 Cf 负责释放；
    // 下标先检查 count，元素归数组所有，cf_to_string 只读复制。
    unsafe {
        let Some(list) = Cf::new(CFLocaleCopyPreferredLanguages()) else { return String::new(); };
        let array = list.0 as CFArrayRef;
        if CFArrayGetCount(array) <= 0 { return String::new(); }
        cf_to_string(CFArrayGetValueAtIndex(array, 0)).unwrap_or_default()
    }
}

/// 读取一个 AX 属性，返回 +1 的对象（失败时带 AXError 码）。
fn ax_copy(el: AXUIElementRef, attr: &str) -> Result<Cf, i32> {
    let key = ax_str(attr);
    let mut value: CFTypeRef = ptr::null();
    // SAFETY: el 是本模块持有的 AXUIElement；key 是有效 CFString；value 是可写输出槽。
    let err = unsafe { AXUIElementCopyAttributeValue(el, key.0 as CFStringRef, &mut value) };
    if err == 0 { Cf::new(value).ok_or(err) } else { Err(err) }
}

fn ax_set(el: AXUIElementRef, attr: &str, value: CFTypeRef) -> i32 {
    let key = ax_str(attr);
    // SAFETY: el 是有效 AXUIElement，key 是有效 CFString，value 是匹配该属性的 CFType。
    unsafe { AXUIElementSetAttributeValue(el, key.0 as CFStringRef, value) }
}

fn ax_trusted_raw() -> bool {
    // SAFETY: 无参数、线程安全的系统查询。
    unsafe { AXIsProcessTrusted() != 0 }
}

/// 是否已获得「辅助功能」权限。
pub fn is_trusted() -> bool { ax_trusted_raw() }

const AX_ERR_API_DISABLED: i32 = -25211;

/// 已授权返回 true；否则弹出系统的辅助功能授权提示（每次启动通常只弹一次）。
pub fn prompt_trust() -> bool {
    if ax_trusted_raw() { return true; }
    // SAFETY: 键值对都是 CoreFoundation 全局常量，字典由 CFDictionaryCreate 复制键值并 +1 持有。
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt as *const c_void];
        let values = [kCFBooleanTrue as *const c_void];
        let options = CFDictionaryCreate(ptr::null(), keys.as_ptr(), values.as_ptr(), 1,
            &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        if options.is_null() { return false; }
        let ok = AXIsProcessTrustedWithOptions(options) != 0;
        CFRelease(options);
        ok
    }
}

/// 打开「系统设置 → 隐私与安全性 → 辅助功能」。
pub fn open_accessibility_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

fn primary_height() -> f64 {
    // SAFETY: CGMainDisplayID 总是返回主屏 ID；CGDisplayBounds 对有效显示返回点坐标边界。
    let bounds = unsafe { CGDisplayBounds(CGMainDisplayID()) };
    bounds.size.height
}

/// 全局鼠标位置，换算成与 AX / CGWindowList 一致的「左上角原点、单位点」坐标。
pub fn pointer_top_left() -> (f64, f64) {
    // SAFETY: NSEvent 类方法只读全局事件状态，可在主线程安全调用。
    let p = NSEvent::mouseLocation();
    (p.x, primary_height() - p.y)
}

/// 鼠标左键当前是否按下。
pub fn left_mouse_down() -> bool {
    // SAFETY: 同上，只读全局按键位图。
    (NSEvent::pressedMouseButtons() & 1) != 0
}

/// Shift 键当前是否按下（桌面编辑器用它切换横/竖分割线）。
pub fn shift_down() -> bool {
    // SAFETY: 只读当前修饰键状态，可在主线程安全调用。
    (NSEvent::modifierFlags_class().0 as u64 & MOD_SHIFT) != 0
}

fn own_pid() -> i32 { std::process::id() as i32 }

#[derive(Clone, Debug)]
pub struct SnapOk {
    pub app: String,
    pub actual: [f64; 4],
}

pub type SnapResult = Result<SnapOk, String>;

struct CgWindow {
    pid: i32,
    bounds: [f64; 4],
    owner: String,
}

fn dict_i32(dict: CFDictionaryRef, key: CFStringRef) -> Option<i32> {
    // SAFETY: dict 是 CGWindowList 返回的有效字典，key 是 CoreGraphics 的键常量。
    unsafe {
        let v = CFDictionaryGetValue(dict, key as *const c_void);
        if v.is_null() { return None; }
        let mut out: i32 = 0;
        if CFNumberGetValue(v, CF_NUMBER_INT, (&mut out as *mut i32).cast()) { Some(out) } else { None }
    }
}

fn dict_f64(dict: CFDictionaryRef, key: CFStringRef) -> Option<f64> {
    // SAFETY: 同上。
    unsafe {
        let v = CFDictionaryGetValue(dict, key as *const c_void);
        if v.is_null() { return None; }
        let mut out: f64 = 0.0;
        if CFNumberGetValue(v, CF_NUMBER_DOUBLE, (&mut out as *mut f64).cast()) { Some(out) } else { None }
    }
}

/// 指针下最上层、层级为 0 且不属于本进程的窗口。
fn cg_window_at(point: (f64, f64), lang: Lang) -> Option<CgWindow> {
    // SAFETY: 返回的数组由 Cf 持有；遍历下标都在 count 范围内；字典取值前检查空指针。
    unsafe {
        let list = CGWindowListCopyWindowInfo(WINDOW_LIST_ON_SCREEN_ONLY | WINDOW_LIST_EXCLUDE_DESKTOP, 0);
        let list = Cf::new(list)?;
        let array = list.0 as CFArrayRef;
        let count = CFArrayGetCount(array);
        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(array, i) as CFDictionaryRef;
            if dict.is_null() { continue; }
            let Some(pid) = dict_i32(dict, kCGWindowOwnerPID) else { continue };
            if pid == own_pid() { continue; }
            if dict_i32(dict, kCGWindowLayer).unwrap_or(0) != 0 { continue; }
            if dict_f64(dict, kCGWindowAlpha).unwrap_or(1.0) < 0.05 { continue; }
            let bounds_ref = CFDictionaryGetValue(dict, kCGWindowBounds as *const c_void);
            if bounds_ref.is_null() { continue; }
            let mut rect = CGRect::default();
            if !CGRectMakeWithDictionaryRepresentation(bounds_ref as CFDictionaryRef, &mut rect) { continue; }
            let (w, h) = (rect.size.width, rect.size.height);
            if w < 80.0 || h < 50.0 { continue; }
            let (x, y) = (rect.origin.x, rect.origin.y);
            if point.0 < x || point.0 >= x + w || point.1 < y || point.1 >= y + h { continue; }
            let owner = CFDictionaryGetValue(dict, kCGWindowOwnerName as *const c_void);
            let owner = cf_to_string(owner).unwrap_or_else(|| tr(lang, Key::Window).into());
            return Some(CgWindow { pid, bounds: [x, y, w, h], owner });
        }
    }
    None
}

/// 开发/诊断用：列出指定进程名（kCGWindowOwnerName）的屏幕上 layer 0 窗口边界
/// [x, y, w, h]（全局左上原点，点）。native_probe 用它定位要测试吸附的目标窗口。
pub fn window_bounds_of_owner(owner: &str) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    // SAFETY: 与 cg_window_at 同样的读取方式：数组由 Cf 持有，下标与空指针都有检查。
    unsafe {
        let Some(list) = Cf::new(CGWindowListCopyWindowInfo(WINDOW_LIST_ON_SCREEN_ONLY | WINDOW_LIST_EXCLUDE_DESKTOP, 0)) else { return out };
        let array = list.0 as CFArrayRef;
        let count = CFArrayGetCount(array);
        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(array, i) as CFDictionaryRef;
            if dict.is_null() { continue; }
            let Some(pid) = dict_i32(dict, kCGWindowOwnerPID) else { continue };
            if pid == own_pid() || dict_i32(dict, kCGWindowLayer).unwrap_or(0) != 0 { continue; }
            if dict_f64(dict, kCGWindowAlpha).unwrap_or(1.0) < 0.05 { continue; }
            let owner_ref = CFDictionaryGetValue(dict, kCGWindowOwnerName as *const c_void);
            if cf_to_string(owner_ref).as_deref() != Some(owner) { continue; }
            let bounds_ref = CFDictionaryGetValue(dict, kCGWindowBounds as *const c_void);
            if bounds_ref.is_null() { continue; }
            let mut rect = CGRect::default();
            if !CGRectMakeWithDictionaryRepresentation(bounds_ref as CFDictionaryRef, &mut rect) { continue; }
            if rect.size.width < 40.0 || rect.size.height < 40.0 { continue; }
            out.push([rect.origin.x, rect.origin.y, rect.size.width, rect.size.height]);
        }
    }
    out
}

fn ax_value_point(value: AXValueRef) -> Option<(f64, f64)> {
    // SAFETY: 先用 AXValueGetType 确认类型，再写入栈上的 CGPoint。
    unsafe {
        if AXValueGetType(value) != AX_VALUE_CGPOINT { return None; }
        let mut p = CGPoint::default();
        if AXValueGetValue(value, AX_VALUE_CGPOINT, (&mut p as *mut CGPoint).cast()) { Some((p.x, p.y)) } else { None }
    }
}

fn ax_value_size(value: AXValueRef) -> Option<(f64, f64)> {
    // SAFETY: 同上。
    unsafe {
        if AXValueGetType(value) != AX_VALUE_CGSIZE { return None; }
        let mut s = CGSize::default();
        if AXValueGetValue(value, AX_VALUE_CGSIZE, (&mut s as *mut CGSize).cast()) { Some((s.width, s.height)) } else { None }
    }
}

/// 读取 AX 窗口的 frame [x, y, w, h]（全局左上原点，点）。
fn ax_frame(win: AXUIElementRef) -> Option<[f64; 4]> {
    let pos = ax_copy(win, "AXPosition").ok()?;
    let size = ax_copy(win, "AXSize").ok()?;
    let (x, y) = ax_value_point(pos.0 as AXValueRef)?;
    let (w, h) = ax_value_size(size.0 as AXValueRef)?;
    Some([x, y, w, h])
}

fn ax_error_text(code: i32, lang: Lang) -> String {
    match code {
        0 => "OK".into(),
        AX_ERR_API_DISABLED => tr(lang, Key::NativeAxDisabled).into(),
        -25212 => tr(lang, Key::NativeWindowGone).into(),
        -25204 => tr(lang, Key::NativeAppNotResponding).into(),
        -25205 => tr(lang, Key::NativeUnsupportedAttr).into(),
        -25201 => tr(lang, Key::NativeAxCallFailed).into(),
        -25202 => tr(lang, Key::NativeInvalidArg).into(),
        -25214 => tr(lang, Key::NativeAxTimeout).into(),
        other => tf(lang, Key::NativeAxError, &[&other.to_string()]),
    }
}

/// 在目标 App 的 AX 窗口列表里找出与 CG 窗口边界最接近的窗口（+1 持有）。
fn ax_find_window(pid: i32, bounds_hint: [f64; 4], lang: Lang) -> Result<Cf, String> {
    // SAFETY: AXUIElementCreateApplication 返回 +1 的 AXUIElement，由 Cf 释放；
    // AXUIElementSetMessagingTimeout 防止目标 App 卡死时无限阻塞。
    let app = unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() { return Err(tr(lang, Key::NativeAppElement).into()); }
        AXUIElementSetMessagingTimeout(app, 0.4);
        Cf::new(app).ok_or_else(|| tr(lang, Key::NativeAppElement).to_string())?
    };
    let mut best: Option<(f64, *const c_void)> = None;
    let mut last_err = -25201;
    match ax_copy(app.0, "AXWindows") {
        Ok(list) => {
            // SAFETY: list 是 CFArray，下标都在 count 内；元素归数组所有，需要 CFRetain 后再带出。
            unsafe {
                let array = list.0 as CFArrayRef;
                let count = CFArrayGetCount(array);
                for i in 0..count {
                    let win = CFArrayGetValueAtIndex(array, i);
                    if win.is_null() { continue; }
                    let Some(f) = ax_frame(win) else { continue };
                    let score = (f[0] - bounds_hint[0]).abs() + (f[1] - bounds_hint[1]).abs()
                        + (f[2] - bounds_hint[2]).abs() + (f[3] - bounds_hint[3]).abs();
                    if best.is_none_or(|(s, _)| score < s) {
                        CFRetain(win);
                        if let Some((_, old)) = best.replace((score, win)) { CFRelease(old); }
                    }
                }
            }
        }
        Err(err) => { last_err = err; }
    }
    if let Some((_, win)) = best {
        // SAFETY: win 已在上面的循环里 CFRetain，+1 计数交给 Cf。
        return Ok(Cf(win));
    }
    match ax_copy(app.0, "AXFocusedWindow") {
        Ok(win) => Ok(win),
        Err(err) => Err(tf(lang, Key::NativeWindowRead, &[&ax_error_text(if err != 0 { err } else { last_err }, lang)])),
    }
}

/// 兜底：用辅助功能命中测试找指针下的窗口（CGWindowList 拿不到时用）。
fn ax_window_at_point(point: (f64, f64)) -> Option<(i32, [f64; 4], Cf)> {
    // SAFETY: 系统级 AX 元素与命中测试返回值都由 Cf 释放。
    unsafe {
        let system = Cf::new(AXUIElementCreateSystemWide())?;
        let mut el: AXUIElementRef = ptr::null();
        if AXUIElementCopyElementAtPosition(system.0, point.0 as f32, point.1 as f32, &mut el) != 0 { return None; }
        let mut cur = Cf::new(el)?;
        for _ in 0..10 {
            if let Ok(role) = ax_copy(cur.0, "AXRole") {
                if cf_to_string(role.0).as_deref() == Some("AXWindow") {
                    let mut pid: i32 = 0;
                    if AXUIElementGetPid(cur.0, &mut pid) != 0 || pid == own_pid() { return None; }
                    let frame = ax_frame(cur.0)?;
                    return Some((pid, frame, cur));
                }
            }
            match ax_copy(cur.0, "AXParent") {
                Ok(parent) if !parent.0.is_null() => cur = parent,
                _ => break,
            }
        }
    }
    None
}

fn make_ax_value(kind: u32, bytes: *const c_void) -> Option<Cf> {
    // SAFETY: kind 与 bytes 指向的 CGPoint/CGSize 匹配；AXValueCreate 返回 +1 的 AXValue。
    Cf::new(unsafe { AXValueCreate(kind, bytes) })
}

fn ax_set_point(win: AXUIElementRef, x: f64, y: f64) -> i32 {
    let p = CGPoint { x, y };
    match make_ax_value(AX_VALUE_CGPOINT, (&p as *const CGPoint).cast()) {
        Some(v) => ax_set(win, "AXPosition", v.0),
        None => -25202,
    }
}

fn ax_set_size(win: AXUIElementRef, w: f64, h: f64) -> i32 {
    let s = CGSize { width: w, height: h };
    match make_ax_value(AX_VALUE_CGSIZE, (&s as *const CGSize).cast()) {
        Some(v) => ax_set(win, "AXSize", v.0),
        None => -25202,
    }
}

fn ax_is_fullscreen(win: AXUIElementRef) -> bool {
    let Ok(fs) = ax_copy(win, "AXFullScreen") else { return false };
    // SAFETY: 先确认 CFType 是 CFBoolean 再取值。
    unsafe { CFGetTypeID(fs.0) == CFBooleanGetTypeID() && CFBooleanGetValue(fs.0) }
}

fn frame_offset(a: [f64; 4], b: [f64; 4]) -> f64 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs()).max((a[3] - b[3]).abs())
}

/// 把窗口移到目标 frame：先退出全屏（若有），再按 尺寸→位置→尺寸 设置，
/// 这样无论窗口原来比目标大还是小，都能避开 macOS 的屏幕边界约束。
fn ax_apply_frame(win: AXUIElementRef, target: [f64; 4], lang: Lang) -> Result<[f64; 4], String> {
    if ax_is_fullscreen(win) {
        // SAFETY: kCFBooleanFalse 是 CoreFoundation 全局常量。
        let err = ax_set(win, "AXFullScreen", unsafe { kCFBooleanFalse });
        if err != 0 {
            return Err(tf(lang, Key::NativeExitFullscreen, &[&ax_error_text(err, lang)]));
        }
        std::thread::sleep(Duration::from_millis(320));
    }
    let [x, y, w, h] = target;
    let first = ax_set_size(win, w, h);
    if first == AX_ERR_API_DISABLED { return Err(ax_error_text(first, lang)); }
    let _ = ax_set_point(win, x, y);
    let _ = ax_set_size(win, w, h);
    let mut actual = ax_frame(win).unwrap_or(target);
    if frame_offset(actual, target) > 2.0 {
        // 有些 App 第一次设置尺寸会被旧位置限制，再来一轮 位置→尺寸。
        let e = ax_set_point(win, x, y);
        if e == AX_ERR_API_DISABLED { return Err(ax_error_text(e, lang)); }
        let e = ax_set_size(win, w, h);
        if e == AX_ERR_API_DISABLED { return Err(ax_error_text(e, lang)); }
        if let Some(f) = ax_frame(win) { actual = f; }
    }
    Ok(actual)
}

// ----- 纯修饰键的按住式全局快捷键（⌃⌥，不需要辅助功能/输入监控权限） -----

const MOD_SHIFT: u64 = 1 << 17;
const MOD_CONTROL: u64 = 1 << 18;
const MOD_OPTION: u64 = 1 << 19;
const MOD_COMMAND: u64 = 1 << 20;

thread_local! {
    /// 监听 token 必须活到进程结束，否则 AppKit 会把监听一起移除。
    static MODIFIER_MONITORS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
    /// 上一次回调的组合键状态，用来只在「刚按下 / 刚松开」时触发一次。
    static MODIFIER_HOLD_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

fn flags_for(flags: u64, combo: &ModifierCombo) -> bool {
    combo.matches(flags & MOD_CONTROL != 0, flags & MOD_OPTION != 0, flags & MOD_SHIFT != 0, flags & MOD_COMMAND != 0)
}

fn dispatch_modifier_flags(combo: &ModifierCombo, callback: &Arc<dyn Fn(bool) + Send + Sync + 'static>, flags: u64) {
    let down = flags_for(flags, combo);
    let changed = MODIFIER_HOLD_ACTIVE.with(|active| {
        let prev = active.get();
        if prev == down { false } else { active.set(down); true }
    });
    if !changed { return; }
    // 回调里即使 panic 也不能穿过 Objective-C 边界。
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(down)));
}

/// 安装「只按住修饰键」的全局快捷键，例如同时按住 ⌃⌥（不需要按 S）。
/// 用 NSEvent 的全局 + 本地 FlagsChanged 监听，只读修饰键状态、不拦截任何按键；
/// callback(true) 表示组合键刚被完整按住，callback(false) 表示刚松开（多按/少按一个修饰键也算松开）。
pub fn install_modifier_hold(combo: ModifierCombo, callback: Arc<dyn Fn(bool) + Send + Sync + 'static>) {
    // 安装时如果组合键已经按着，就把它视为已激活，避免漏掉一次 press 后又重复触发。
    let now = NSEvent::modifierFlags_class().0 as u64;
    MODIFIER_HOLD_ACTIVE.with(|active| active.set(flags_for(now, &combo)));
    let mask = NSEventMask::FlagsChanged;

    let combo_global = combo;
    let cb_global = callback.clone();
    let global_block = RcBlock::new(move |event: NonNull<NSEvent>| {
        // SAFETY: AppKit 在监听回调中传入当前事件的 NSEvent 指针；回调在主线程同步执行。
        let flags = unsafe { event.as_ref() }.modifierFlags().0 as u64;
        dispatch_modifier_flags(&combo_global, &cb_global, flags);
    });
    let combo_local = combo;
    let cb_local = callback;
    let local_block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: 同上；本地监听只观察，返回原事件让系统继续分发。
        let flags = unsafe { event.as_ref() }.modifierFlags().0 as u64;
        dispatch_modifier_flags(&combo_local, &cb_local, flags);
        event.as_ptr()
    });
    // SAFETY: 两个 block 在调用后由 AppKit 复制持有；返回的 token 存进线程局部变量，随进程退出。
    unsafe {
        let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global_block);
        let local = NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local_block);
        MODIFIER_MONITORS.with(|monitors| {
            let mut monitors = monitors.borrow_mut();
            if let Some(token) = global { monitors.push(token); }
            if let Some(token) = local { monitors.push(token); }
        });
    }
}

/// 指针下需要被吸附的窗口（按下快捷键的瞬间记下，或拖动结束的瞬间查找）。
#[derive(Clone, Debug)]
pub struct TargetWindow {
    pub pid: i32,
    pub bounds: [f64; 4],
    pub owner: String,
}

/// 查找指针下的目标窗口：优先 CGWindowList（不会撞到自己的叠加层），拿不到再用 AX 命中测试兜底。
pub fn target_at(point: (f64, f64), lang: Lang) -> Option<TargetWindow> {
    if let Some(cg) = cg_window_at(point, lang) {
        return Some(TargetWindow { pid: cg.pid, bounds: cg.bounds, owner: cg.owner });
    }
    ax_window_at_point(point).map(|(pid, bounds, _win)| TargetWindow { pid, bounds, owner: tr(lang, Key::Window).into() })
}

/// 把之前记下的目标窗口移动到 target（全局左上原点，点）。
pub fn snap_target(target: &TargetWindow, frame: [f64; 4], lang: Lang) -> SnapResult {
    if !ax_trusted_raw() {
        return Err(tr(lang, Key::NativePermissionDenied).into());
    }
    let win = ax_find_window(target.pid, target.bounds, lang)?;
    let actual = ax_apply_frame(win.0, frame, lang)?;
    Ok(SnapOk { app: target.owner.clone(), actual })
}

/// 找到指针下的窗口并把它的 AX frame 设成 target（全局左上原点，点）。
/// 拖动模式用：鼠标松开时，被拖动的窗口就在指针下。
pub fn snap_under_pointer(point: (f64, f64), target: [f64; 4], lang: Lang) -> SnapResult {
    if !ax_trusted_raw() {
        return Err(tr(lang, Key::NativePermissionDenied).into());
    }
    let found = target_at(point, lang).ok_or_else(|| tr(lang, Key::NativeNoWindow).to_string())?;
    snap_target(&found, target, lang)
}

/// 当前最前台 App 的名字（兜底显示用）。
pub fn frontmost_app_name(lang: Lang) -> String {
    tr(lang, Key::Window).into()
}

/// 把已经显示的主窗口搬到当前激活的 Space（包括其它 App 的全屏 Space）并置前，
/// 让从系统栏「打开 SnapDesk 窗口」时窗口落在用户眼前，而不是留在上次所在 Space。
/// 窗口未创建、已隐藏（Rune 认为不可见）或不在主线程时返回 false，交给 Rune 的 open() 显示；
/// 主窗口的 collectionBehavior 已设为 MoveToActiveSpace | FullScreenAuxiliary，显示时会落到当前 Space。
pub fn present_on_active_space(window: &rune::WindowHandle) -> bool {
    if MainThreadMarker::new().is_none() { return false; }
    let Ok(presented) = window.with_raw_handle(|handle| {
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else { return false; };
        // SAFETY: 在主线程拿到存活的 NSView（winit 的视图），它属于同一个 NSWindow；只在回调内使用指针，
        // 不保留到回调外。NSApplication.sharedApplication 与这些无参数/单 nil 参数方法都是 AppKit 常规调用。
        unsafe {
            let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
            let ns_window: *mut AnyObject = msg_send![view, window];
            if ns_window.is_null() { return false; }
            let visible: Bool = msg_send![ns_window, isVisible];
            if !visible.as_bool() { return false; }
            let mini: Bool = msg_send![ns_window, isMiniaturized];
            if mini.as_bool() {
                let _: () = msg_send![ns_window, deminiaturize: ptr::null::<AnyObject>()];
            }
            let on_active: Bool = msg_send![ns_window, isOnActiveSpace];
            if !on_active.as_bool() {
                // MoveToActiveSpace 只在重新 order in 时生效：先把仍在其它 Space 的窗口 orderOut。
                let _: () = msg_send![ns_window, orderOut: ptr::null::<AnyObject>()];
            }
            let ns_app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if !ns_app.is_null() {
                // SAFETY: 与 winit/AppKit 常规激活一致；菜单栏应用也要靠它把窗口带到前台。
                let _: () = msg_send![ns_app, activateIgnoringOtherApps: true];
            }
            let _: () = msg_send![ns_window, makeKeyAndOrderFront: ptr::null::<AnyObject>()];
            true
        }
    }) else { return false; };
    presented
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ax_primitives_do_not_panic() {
        // 只做无副作用的查询，不移动任何真实窗口。
        let _ = is_trusted();
        let (x, y) = pointer_top_left();
        assert!(x.is_finite() && y.is_finite());
        let _ = left_mouse_down();
        let _ = shift_down();
        let _ = frontmost_app_name(Lang::ZhHans);
        assert!(!system_language_tag().is_empty(), "macOS preferred language tag should be readable");
    }
}
