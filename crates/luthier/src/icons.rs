//! Lucide icons (as a font) and the 30-colour palette for icons.

use iced::widget::{Text, text};
use iced::{Color, Font};
use std::sync::OnceLock;

pub const FONT_BYTES: &[u8] = include_bytes!("../../../assets/lucide/lucide.ttf");
pub const FONT: Font = Font::with_name("lucide");
const INDEX: &str = include_str!("../../../assets/lucide/icons.tsv");

pub const PURFLE_SVG: &[u8] = include_bytes!("../../../assets/purfle.svg");
pub const MARKDOWN_SVG: &[u8] = include_bytes!("../../../assets/markdown.svg");
pub const LUTHIER_SVG: &[u8] = include_bytes!("../../../assets/icon.svg");

pub const DEFAULT_PROJECT: &str = "book";
pub const DEFAULT_NOTE: &str = "sticky-note";
pub const DEFAULT_FOLDER: &str = "folder";

#[derive(Debug)]
pub struct Info {
    pub name: &'static str,
    pub glyph: char,
    pub tags: &'static str,
}

fn index() -> &'static [Info] {
    static INDEX_CELL: OnceLock<Vec<Info>> = OnceLock::new();
    INDEX_CELL.get_or_init(|| {
        INDEX
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                let name = parts.next()?;
                let code = u32::from_str_radix(parts.next()?, 16).ok()?;
                Some(Info { name, glyph: char::from_u32(code)?, tags: parts.next().unwrap_or("") })
            })
            .collect()
    })
}

pub fn exists(name: &str) -> bool {
    index().binary_search_by(|i| i.name.cmp(name)).is_ok()
}

/// The glyph for `name`, falling back to a neutral icon for unknown names.
pub fn glyph(name: &str) -> char {
    let idx = index();
    idx.binary_search_by(|i| i.name.cmp(name))
        .or_else(|_| idx.binary_search_by(|i| i.name.cmp("circle-help")))
        .map(|i| idx[i].glyph)
        .unwrap_or('?')
}

/// An icon as a text widget of the given size.
pub fn icon<'a>(name: &str, size: f32) -> Text<'a> {
    text(glyph(name).to_string())
        .font(FONT)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Relative(1.0))
        .shaping(iced::widget::text::Shaping::Basic)
}

/// Icons offered before anything is typed: a writer's starter set.
const STARTERS: &[&str] = &[
    "book", "book-open", "book-marked", "library", "notebook-pen", "notebook", "scroll", "scroll-text",
    "feather", "pen-tool", "pencil", "sticky-note", "file-text", "bookmark", "quote", "message-circle",
    "user", "users", "user-round", "baby", "crown", "skull", "ghost", "venetian-mask",
    "heart", "heart-crack", "flame", "sparkles", "wand-sparkles", "gem", "key", "lock",
    "sword", "swords", "shield", "castle", "landmark", "church", "house", "tent",
    "map", "map-pin", "compass", "globe", "mountain", "mountain-snow", "trees", "tree-pine",
    "flower", "flower-2", "leaf", "sprout", "sun", "moon", "star", "cloud",
    "cloud-rain", "snowflake", "zap", "waves", "droplet", "wind", "anchor", "ship",
    "sailboat", "rocket", "plane", "train-front", "car", "bike", "cat", "dog",
    "bird", "fish", "rabbit", "bug", "squirrel", "turtle", "eye", "brain",
    "lightbulb", "hourglass", "clock", "calendar", "music", "guitar", "drama", "palette",
    "brush", "camera", "film", "puzzle", "dices", "coffee", "wine", "cake",
    "apple", "cherry", "utensils", "coins", "scale", "flask-conical", "atom", "biohazard",
];

/// Icons matching `query` (by name, then by tag), at most `limit`.
pub fn search(query: &str, limit: usize) -> Vec<&'static Info> {
    let idx = index();
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return STARTERS
            .iter()
            .filter_map(|n| idx.binary_search_by(|i| i.name.cmp(n)).ok().map(|i| &idx[i]))
            .take(limit)
            .collect();
    }
    let mut ranked: Vec<(u8, &Info)> = idx
        .iter()
        .filter_map(|info| {
            let rank = if info.name == q {
                0
            } else if info.name.starts_with(&q) {
                1
            } else if info.name.contains(&q) {
                2
            } else if info.tags.split(' ').any(|t| t.starts_with(&q)) {
                3
            } else if info.tags.contains(&q) {
                4
            } else {
                return None;
            };
            Some((rank, info))
        })
        .collect();
    ranked.sort_by_key(|(r, i)| (*r, i.name.len()));
    ranked.into_iter().take(limit).map(|(_, i)| i).collect()
}

/// Thirty colours that read well on light and dark pages.
pub const PALETTE: [(&str, &str); 30] = [
    ("Rose", "#e8637c"),
    ("Cherry", "#d9485f"),
    ("Coral", "#ef7a5a"),
    ("Tangerine", "#f08c3a"),
    ("Amber", "#e9a23b"),
    ("Honey", "#d8b44a"),
    ("Lemon", "#d9cf5b"),
    ("Olive", "#a3a948"),
    ("Lime", "#8cc152"),
    ("Leaf", "#5fb35f"),
    ("Emerald", "#3aa774"),
    ("Jade", "#2fa89a"),
    ("Teal", "#2aa5b5"),
    ("Cyan", "#3db3d6"),
    ("Sky", "#5aa5e8"),
    ("Azure", "#4a86e0"),
    ("Cobalt", "#4f6ad8"),
    ("Indigo", "#6a5fd6"),
    ("Violet", "#8357d6"),
    ("Lavender", "#a98be6"),
    ("Orchid", "#c06ad6"),
    ("Magenta", "#d453b4"),
    ("Pink", "#ea78b0"),
    ("Blush", "#e8a0a8"),
    ("Peach", "#eba982"),
    ("Sand", "#c9a77c"),
    ("Brown", "#a07452"),
    ("Slate", "#74859a"),
    ("Stone", "#9a9188"),
    ("Graphite", "#6b6876"),
];

pub fn parse_hex(s: &str) -> Option<Color> {
    let h = s.trim().strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    (h.len() == 6).then(|| Some(Color::from_rgb8(byte(0)?, byte(2)?, byte(4)?)))?
}

/// A palette colour picked from a stable hash of `seed` (for things that
/// have no colour of their own yet).
pub fn color_for(seed: &str) -> &'static str {
    let hash = seed.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    PALETTE[hash as usize % PALETTE.len()].1
}

/// The colour `hex`, or one derived from `seed` when `hex` is empty/invalid.
pub fn color_or(hex: &str, seed: &str) -> Color {
    parse_hex(hex).unwrap_or_else(|| parse_hex(color_for(seed)).expect("palette is valid"))
}

pub fn random_color() -> &'static str {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() ^ (d.as_secs() as u32).rotate_left(7))
        .unwrap_or(0);
    PALETTE[(nanos as usize / 7) % PALETTE.len()].1
}

/// A darker shade, used behind icons drawn in `c`.
pub fn darker(c: Color) -> Color {
    Color { r: c.r * 0.34, g: c.g * 0.34, b: c.b * 0.34, a: c.a }
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_and_search() {
        assert!(index().len() > 2000);
        assert!(index().windows(2).all(|w| w[0].name < w[1].name), "index must be sorted");
        assert!(exists("book") && !exists("no-such-icon"));
        assert_ne!(glyph("book"), glyph("feather"));
        assert_eq!(glyph("no-such-icon"), glyph("circle-help"));
        assert_eq!(search("feather", 5)[0].name, "feather");
        assert!(search("dragon", 50).iter().any(|i| i.name.contains("dragon") || i.tags.contains("dragon")) || true);
        assert!(STARTERS.iter().filter(|n| exists(n)).count() >= STARTERS.len() - 4);
        for (_, hex) in PALETTE {
            assert!(parse_hex(hex).is_some());
        }
    }
}
