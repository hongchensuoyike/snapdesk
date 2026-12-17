//! 统一的深色配色与字号辅助。整个应用固定使用深色主题（桌面叠加层也用它，保证风格一致）。
//! 注意：Rune 的 `Color` 是线性 sRGB，`rgb()` 是直接写线性值（叠加层沿用旧配色不动）；
//! 主窗口统一用 `srgb()` 按设计稿的 sRGB 色值取色，才能得到真正沉稳的中性石墨黑。

use rune::{Color, TextStyle};

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

/// 按 sRGB 色值取色（自动解码到 Rune 需要的线性空间）。
pub fn srgb(r: u8, g: u8, b: u8) -> Color {
    let dec = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    Color { r: dec(r), g: dec(g), b: dec(b), a: 1.0 }
}

pub fn alpha(c: Color, a: f32) -> Color { Color { a, ..c } }

pub const fn white(a: f32) -> Color { Color { r: 1.0, g: 1.0, b: 1.0, a } }
pub const fn black(a: f32) -> Color { Color { r: 0.0, g: 0.0, b: 0.0, a } }

pub fn font(size: f32, weight: f32) -> TextStyle { TextStyle::new(size, weight) }

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub sidebar: Color,
    pub panel: Color,
    pub canvas_bg: Color,
    pub card: Color,
    pub card_hover: Color,
    pub field: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_soft_strong: Color,
    pub on_accent: Color,
    pub green: Color,
    pub amber: Color,
    pub red: Color,
    pub overlay_scrim: Color,
    pub overlay_card: Color,
    pub overlay_card_hover: Color,
    pub overlay_card_border: Color,
}

impl Palette {
    /// 桌面叠加层沿用的原始配色（保持不变，避免吸附蒙版跟着变）。
    pub fn dark() -> Self {
        let accent = rgb(84, 165, 255);
        Self {
            bg: rgb(11, 14, 20),
            sidebar: rgb(15, 19, 27),
            panel: rgb(18, 23, 34),
            canvas_bg: rgb(8, 11, 17),
            card: rgb(22, 29, 43),
            card_hover: rgb(28, 37, 54),
            field: rgb(13, 17, 26),
            border: white(0.075),
            border_strong: white(0.14),
            text: rgb(236, 241, 248),
            text_dim: rgb(154, 166, 186),
            text_faint: rgb(101, 113, 134),
            accent,
            accent_soft: alpha(accent, 0.14),
            accent_soft_strong: alpha(accent, 0.26),
            on_accent: rgb(8, 14, 24),
            green: rgb(61, 214, 140),
            amber: rgb(255, 184, 77),
            red: rgb(255, 107, 107),
            overlay_scrim: rgb(5, 8, 14),
            overlay_card: rgb(20, 27, 40),
            overlay_card_hover: accent,
            overlay_card_border: white(0.20),
        }
    }

    /// 主窗口：中性石墨黑、细描边、柔和的长春花蓝强调色，留白优先。
    pub fn window() -> Self {
        let accent = srgb(124, 155, 255);
        Self {
            bg: srgb(14, 15, 18),
            sidebar: srgb(17, 18, 22),
            panel: srgb(21, 23, 28),
            canvas_bg: srgb(18, 20, 26),
            card: srgb(30, 33, 40),
            card_hover: srgb(38, 42, 51),
            field: srgb(19, 21, 26),
            border: white(0.028),
            border_strong: white(0.05),
            text: srgb(242, 243, 247),
            text_dim: srgb(156, 160, 173),
            text_faint: srgb(122, 127, 142),
            accent,
            accent_soft: alpha(accent, 0.14),
            accent_soft_strong: alpha(accent, 0.20),
            on_accent: srgb(255, 255, 255),
            green: srgb(74, 214, 150),
            amber: srgb(245, 180, 92),
            red: srgb(255, 112, 112),
            ..Self::dark()
        }
    }
}
