//! 统一的深色配色与字号辅助。整个应用固定使用深色主题（桌面叠加层也用它，保证风格一致）。

use rune::{Color, TextStyle};

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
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
}
