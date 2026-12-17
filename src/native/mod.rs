//! 平台桥接：macOS 用辅助功能（AXUIElement）移动/缩放其他 App 的窗口，
//! 用 CoreGraphics 窗口列表找指针下的窗口，用 AppKit 读全局鼠标位置与按键状态。
//! 其他平台只保留空实现，方便 cargo check。
//!
//! 跨平台共用的纯数据在本模块、纯规则在 `rules`（无 unsafe、可单测）；
//! 所有 `unsafe` FFI 只出现在 `macos.rs` 并逐条写 SAFETY 注释。

pub mod rules;

/// 指针下需要被吸附的窗口（按下快捷键的瞬间记下，或拖动结束的瞬间查找）。
#[derive(Clone, Debug)]
pub struct TargetWindow {
    pub pid: i32,
    pub bounds: [f64; 4],
    pub owner: String,
}

/// 吸附结果：目标 App 名与 AX 读回的实际 frame。
#[derive(Clone, Debug)]
pub struct SnapOk {
    pub app: String,
    pub actual: [f64; 4],
}

pub type SnapResult = Result<SnapOk, String>;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod stub;
#[cfg(not(target_os = "macos"))]
pub use stub::*;
