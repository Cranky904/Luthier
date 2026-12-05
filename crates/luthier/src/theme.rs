//! Colour themes, loadable from `~/.config/luthier/themes/*.toml`.

use iced::Color;
use luthier_editor::Colors;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A colour written as `#rrggbb` or `#rrggbbaa` in theme files.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hex(pub Color);

impl Serialize for Hex {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let [r, g, b, a] = self.0.into_rgba8();
        if a == 255 {
            s.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}"))
        } else {
            s.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
        }
    }
}

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        parse_hex(&s)
            .map(Hex)
            .ok_or_else(|| serde::de::Error::custom(format!("invalid colour “{s}”, expected #rrggbb or #rrggbbaa")))
    }
}

fn parse_hex(s: &str) -> Option<Color> {
    let h = s.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some(Color::from_rgb8(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Color::from_rgba8(byte(0)?, byte(2)?, byte(4)?, byte(6)? as f32 / 255.0)),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    /// Opacity of the area around the page (0 = fully see-through, 1 = solid).
    pub margin_opacity: f32,
    pub margin: Hex,
    pub page: Hex,
    pub sidebar: Hex,
    pub border: Hex,
    pub text: Hex,
    pub heading: Hex,
    pub muted: Hex,
    pub markup: Hex,
    pub quote: Hex,
    pub link: Hex,
    pub code: Hex,
    pub accent: Hex,
    pub caret: Hex,
    pub selection: Hex,
    pub search_match: Hex,
    pub search_current: Hex,
    pub danger: Hex,
    pub success: Hex,
}

fn c(hex: &str) -> Hex {
    Hex(parse_hex(hex).expect("valid built-in colour"))
}

impl Theme {
    pub fn night() -> Self {
        Self {
            name: "Lavender Night".into(),
            dark: true,
            margin_opacity: 0.82,
            margin: c("#17141e"),
            page: c("#221e2a"),
            sidebar: c("#1c1924"),
            border: c("#332d3f"),
            text: c("#e4def0"),
            heading: c("#f4f0fb"),
            muted: c("#8f879e"),
            markup: c("#776d8a"),
            quote: c("#c5b9de"),
            link: c("#b49ef2"),
            code: c("#dcc89a"),
            accent: c("#9c80d9"),
            caret: c("#b49ef2"),
            selection: c("#9c80d959"),
            search_match: c("#e0b05040"),
            search_current: c("#e0b0509a"),
            danger: c("#e57c8a"),
            success: c("#8fcf9f"),
        }
    }

    pub fn day() -> Self {
        Self {
            name: "Lavender Day".into(),
            dark: false,
            margin_opacity: 0.80,
            margin: c("#e9e4f2"),
            page: c("#fbfaf7"),
            sidebar: c("#f1edf7"),
            border: c("#d9d1e6"),
            text: c("#2c2635"),
            heading: c("#1d1824"),
            muted: c("#7a7186"),
            markup: c("#a79bb9"),
            quote: c("#5d4d7c"),
            link: c("#6a48b8"),
            code: c("#87622a"),
            accent: c("#7a4ec6"),
            caret: c("#7a4ec6"),
            selection: c("#9c80d94d"),
            search_match: c("#f0c04a55"),
            search_current: c("#f0a020a0"),
            danger: c("#c0364a"),
            success: c("#2f8a4c"),
        }
    }

    pub fn builtins() -> Vec<Self> {
        vec![Self::night(), Self::day()]
    }

    /// Built-ins plus every valid `*.toml` in `dir` (user themes override
    /// built-ins with the same name). Invalid files are reported, not fatal.
    pub fn load_all(dir: &Path) -> (Vec<Self>, Vec<String>) {
        let mut themes = Self::builtins();
        let mut errors = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return (themes, errors);
        };
        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        paths.sort();
        for path in paths {
            let parsed = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|s| toml::from_str::<Theme>(&s).map_err(|e| e.message().to_owned()));
            match parsed {
                Ok(theme) => {
                    themes.retain(|t| t.name != theme.name);
                    themes.push(theme);
                }
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        (themes, errors)
    }

    pub fn margin_color(&self) -> Color {
        Color { a: self.margin_opacity.clamp(0.0, 1.0), ..self.margin.0 }
    }

    pub fn editor_colors(&self) -> Colors {
        Colors {
            margin: self.margin_color(),
            page: self.page.0,
            text: self.text.0,
            heading: self.heading.0,
            markup: self.markup.0,
            quote: self.quote.0,
            link: self.link.0,
            code: self.code.0,
            muted: self.muted.0,
            caret: self.caret.0,
            selection: self.selection.0,
            search_match: self.search_match.0,
            search_current: self.search_current.0,
            scrollbar: Color { a: 0.25, ..self.muted.0 },
        }
    }

    /// The iced theme used for stock widgets (buttons, inputs, scrollables).
    pub fn iced(&self) -> iced::Theme {
        iced::Theme::custom(
            self.name.clone(),
            iced::theme::Palette {
                background: self.page.0,
                text: self.text.0,
                primary: self.accent.0,
                success: self.success.0,
                warning: self.code.0,
                danger: self.danger.0,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_roundtrip_through_toml() {
        for theme in Theme::builtins() {
            let text = toml::to_string_pretty(&theme).unwrap();
            let back: Theme = toml::from_str(&text).unwrap();
            assert_eq!(back, theme);
        }
        assert!(parse_hex("#12345").is_none());
        assert_eq!(parse_hex("#ff000080").unwrap().into_rgba8(), [255, 0, 0, 128]);
    }
}
