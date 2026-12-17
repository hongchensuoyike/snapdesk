//! 平台桥接：macOS 用辅助功能（AXUIElement）移动/缩放其他 App 的窗口，
//! 用 CoreGraphics 窗口列表找指针下的窗口，用 AppKit 读全局鼠标位置与按键状态。
//! 其他平台只保留空实现，方便 cargo check。

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod stub;
#[cfg(not(target_os = "macos"))]
pub use stub::*;
