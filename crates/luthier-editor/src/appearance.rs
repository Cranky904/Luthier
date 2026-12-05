//! How the editor looks: fonts, sizes, column width and colours.

use crate::syntax::{Role, Style};
use iced::font::{self, Font};
use iced::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Area outside the page column (may be translucent).
    pub margin: Color,
    /// The page column behind the text.
    pub page: Color,
    pub text: Color,
    pub heading: Color,
    pub markup: Color,
    pub quote: Color,
    pub link: Color,
    pub code: Color,
    pub muted: Color,
    pub caret: Color,
    pub selection: Color,
    pub search_match: Color,
    pub search_current: Color,
    pub scrollbar: Color,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub font: Font,
    pub mono: Font,
    /// Body text size in pixels.
    pub size: f32,
    /// Line height relative to the text size.
    pub line_height: f32,
    /// Maximum width of the text column in pixels.
    pub column_width: f32,
    /// Horizontal padding of the page around the text column.
    pub page_padding: f32,
    /// Space above the first line.
    pub padding_top: f32,
    /// Keeps this many pixels free on the right: the page centres in the
    /// rest (narrowing if it must), e.g. to make room for floating notes.
    pub reserve_right: f32,
    pub colors: Colors,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            font: Font::DEFAULT,
            mono: Font::MONOSPACE,
            size: 19.0,
            line_height: 1.65,
            column_width: 680.0,
            page_padding: 56.0,
            padding_top: 64.0,
            reserve_right: 0.0,
            colors: Colors {
                margin: Color::from_rgba8(0x1b, 0x18, 0x22, 0.85),
                page: Color::from_rgb8(0x24, 0x21, 0x2c),
                text: Color::from_rgb8(0xe6, 0xe1, 0xee),
                heading: Color::from_rgb8(0xf2, 0xee, 0xfa),
                markup: Color::from_rgb8(0x7d, 0x73, 0x8f),
                quote: Color::from_rgb8(0xc4, 0xb8, 0xdc),
                link: Color::from_rgb8(0xb3, 0x9d, 0xf0),
                code: Color::from_rgb8(0xd8, 0xc6, 0x9a),
                muted: Color::from_rgb8(0x8e, 0x86, 0x9c),
                caret: Color::from_rgb8(0xb3, 0x9d, 0xf0),
                selection: Color::from_rgba8(0x9c, 0x80, 0xd9, 0.35),
                search_match: Color::from_rgba8(0xe0, 0xb0, 0x50, 0.25),
                search_current: Color::from_rgba8(0xe0, 0xb0, 0x50, 0.6),
                scrollbar: Color::from_rgba8(0xff, 0xff, 0xff, 0.12),
            },
        }
    }
}

impl Appearance {
    pub fn line_px(&self) -> f32 {
        self.size * self.line_height
    }

    pub fn heading_scale(level: u8) -> f32 {
        match level {
            1 => 1.6,
            2 => 1.4,
            3 => 1.22,
            4 => 1.1,
            _ => 1.0,
        }
    }

    pub(crate) fn font_for(&self, style: &Style) -> Font {
        let mut font = if style.monospace || style.role == Role::Code { self.mono } else { self.font };
        if style.bold || style.heading > 0 {
            font.weight = font::Weight::Bold;
        }
        if style.italic || style.role == Role::Quote {
            font.style = font::Style::Italic;
        }
        font
    }

    pub(crate) fn color_for(&self, style: &Style) -> Color {
        let c = &self.colors;
        match style.role {
            Role::Markup => c.markup,
            Role::Quote => c.quote,
            Role::Link => c.link,
            Role::Code => c.code,
            Role::Muted => c.muted,
            Role::Text if style.heading > 0 => c.heading,
            Role::Text => c.text,
        }
    }

    pub(crate) fn size_for(&self, style: &Style) -> Option<f32> {
        (style.heading > 0).then(|| self.size * Self::heading_scale(style.heading))
    }
}
