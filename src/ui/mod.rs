//! 主窗口界面（Rune 视图）。

pub mod header;
pub mod main_view;
pub mod sidebar;
pub mod theme;
pub mod widgets;
pub mod workbench;

pub use main_view::main_view;

#[cfg(test)]
mod tests;
