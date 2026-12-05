//! Markdown highlighting for Luthier, one paragraph at a time.
//!
//! Block structure that matters for prose (headings, quotes, lists, scene
//! breaks, fenced code) is recognised by hand per line; inline markup
//! (emphasis, strong, strikethrough, code, links) is handed to
//! `pulldown-cmark`. Every byte that is not visible text is tagged
//! [`Role::Markup`], which is what live mode will hide.

use luthier_editor::{LineState, Role, Style, StyleRun, Syntax};
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::ops::Range;

#[derive(Debug, Clone, Copy, Default)]
pub struct Markdown;

const IN_FENCE: u64 = 1;

fn fence_state(ch: char, len: usize) -> LineState {
    LineState(IN_FENCE | (ch as u64) << 8 | (len as u64) << 40)
}

fn fence_of(state: LineState) -> Option<(char, usize)> {
    (state.0 & IN_FENCE != 0).then(|| {
        let ch = char::from_u32(((state.0 >> 8) & 0xFFFF_FFFF) as u32).unwrap_or('`');
        (ch, (state.0 >> 40) as usize)
    })
}

/// `(fence char, length)` if `s` opens or closes a code fence.
fn fence(s: &str) -> Option<(char, usize)> {
    let ch = s.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let len = s.chars().take_while(|c| *c == ch).count();
    (len >= 3).then_some((ch, len))
}

fn is_scene_break(s: &str) -> bool {
    let mut marker = None;
    let mut count = 0;
    for c in s.chars() {
        match c {
            ' ' | '\t' => {}
            '*' | '-' | '_' if marker.is_none() || marker == Some(c) => {
                marker = Some(c);
                count += 1;
            }
            _ => return false,
        }
    }
    count >= 3
}

/// Heading level and the length of `### ` if `s` is an ATX heading.
fn heading(s: &str) -> Option<(u8, usize)> {
    let level = s.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &s[level..];
    if rest.is_empty() {
        return Some((level as u8, level));
    }
    rest.starts_with([' ', '\t']).then(|| (level as u8, level + 1))
}

/// Length of a list marker (`- `, `* `, `+ `, `12. `, `3) `) at the start.
fn list_marker(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        return Some(2);
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && b.len() > digits + 1
        && matches!(b[digits], b'.' | b')')
        && b[digits + 1] == b' '
    {
        return Some(digits + 2);
    }
    None
}

fn markup(range: Range<usize>, base: Style) -> StyleRun {
    StyleRun {
        range,
        style: Style { role: Role::Markup, ..base },
    }
}

impl Syntax for Markdown {
    fn highlight(&self, line: &str, state: LineState, out: &mut Vec<StyleRun>) -> LineState {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();

        if let Some((ch, len)) = fence_of(state) {
            if let Some((c, l)) = fence(trimmed)
                && c == ch
                && l >= len
                && trimmed[l..].trim().is_empty()
            {
                out.push(markup(0..line.len(), Style::default()));
                return LineState::default();
            }
            out.push(StyleRun { range: 0..line.len(), style: Style::role(Role::Code) });
            return state;
        }

        if indent < 4 {
            if let Some((ch, len)) = fence(trimmed) {
                out.push(markup(0..line.len(), Style::default()));
                return fence_state(ch, len);
            }
            if is_scene_break(trimmed) {
                out.push(markup(0..line.len(), Style::default()));
                return LineState::default();
            }
            if let Some((level, prefix)) = heading(trimmed) {
                let base = Style { heading: level, bold: true, ..Style::default() };
                out.push(markup(0..indent + prefix, base));
                inline(line, indent + prefix, base, out);
                return LineState::default();
            }
        }

        let mut pos = indent;
        let mut base = Style::default();
        while line[pos..].starts_with('>') {
            let mut end = pos + 1;
            if line[end..].starts_with(' ') {
                end += 1;
            }
            out.push(markup(pos..end, base));
            base.role = Role::Quote;
            pos = end + (line[end..].len() - line[end..].trim_start().len());
        }
        if let Some(len) = list_marker(&line[pos..]) {
            out.push(markup(pos..pos + len, base));
            pos += len;
        }
        inline(line, pos, base, out);
        LineState::default()
    }
}

/// Highlights inline markup in `line[from..]`.
///
/// Styles are painted per byte: each tag first paints its whole range
/// (delimiters included) as markup *carrying the tag's font style*, then
/// text paints over it. Delimiters therefore share the font of the text they
/// wrap, which matters because the shaper treats `*tiny` as one word and
/// picks one font for it.
fn inline(line: &str, from: usize, base: Style, out: &mut Vec<StyleRun>) {
    let text = &line[from..];
    let lead = text.len() - text.trim_start().len();
    let start = from + lead;
    let text = &line[start..];
    if text.is_empty() {
        return;
    }

    let mut paint: Vec<Option<Style>> = vec![None; text.len()];
    let mut fill = |range: Range<usize>, style: Style| {
        for slot in &mut paint[range.start - start..range.end - start] {
            *slot = Some(style);
        }
    };
    let as_markup = |style: Style| Style { role: Role::Markup, ..style };

    let mut style = base;
    let mut stack = Vec::new();
    let parser = Parser::new_ext(text, Options::ENABLE_STRIKETHROUGH).into_offset_iter();

    for (event, range) in parser {
        let range = start + range.start..start + range.end;
        match event {
            Event::Start(tag) => {
                stack.push(style);
                match tag {
                    Tag::Emphasis => style.italic = true,
                    Tag::Strong => style.bold = true,
                    Tag::Strikethrough => style.strikethrough = true,
                    Tag::Link { .. } | Tag::Image { .. } => style.role = Role::Link,
                    _ => {}
                }
                fill(range, as_markup(style));
            }
            Event::End(_) => style = stack.pop().unwrap_or(base),
            Event::Text(_) => fill(range, style),
            Event::Code(_) => {
                let s = &line[range.clone()];
                let ticks = s.chars().take_while(|c| *c == '`').count();
                let inner = range.start + ticks..range.end.saturating_sub(ticks).max(range.start + ticks);
                fill(range, Style { monospace: true, ..as_markup(style) });
                fill(inner, Style { role: Role::Code, monospace: true, ..style });
            }
            Event::InlineHtml(_) | Event::Html(_) => fill(range, Style { role: Role::Muted, ..style }),
            _ => {}
        }
    }

    // Unpainted bytes are syntax the parser swallowed (e.g. an escape's
    // backslash), except trailing spaces, which are just space.
    let visible_end = text.trim_end().len();
    let mut i = 0;
    while i < paint.len() {
        let style = paint[i].unwrap_or(if i < visible_end { as_markup(base) } else { base });
        let mut j = i + 1;
        while j < paint.len() && paint[j].unwrap_or(if j < visible_end { as_markup(base) } else { base }) == style {
            j += 1;
        }
        out.push(StyleRun { range: start + i..start + j, style });
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(line: &str, state: LineState) -> (Vec<(String, Role, bool, bool)>, LineState) {
        let mut out = Vec::new();
        let next = Markdown.highlight(line, state, &mut out);
        (
            out.into_iter()
                .map(|r| (line[r.range].to_owned(), r.style.role, r.style.italic, r.style.bold))
                .collect(),
            next,
        )
    }

    #[test]
    fn emphasis_and_delimiters() {
        let (r, _) = runs("She *ran* **fast**.", LineState::default());
        assert_eq!(
            r,
            [
                ("She ".into(), Role::Text, false, false),
                ("*".into(), Role::Markup, true, false),
                ("ran".into(), Role::Text, true, false),
                ("*".into(), Role::Markup, true, false),
                (" ".into(), Role::Text, false, false),
                ("**".into(), Role::Markup, false, true),
                ("fast".into(), Role::Text, false, true),
                ("**".into(), Role::Markup, false, true),
                (".".into(), Role::Text, false, false),
            ]
        );
    }

    #[test]
    fn heading_quote_list() {
        let (r, _) = runs("## Part *Two*", LineState::default());
        assert_eq!(r[0].0, "## ");
        assert_eq!(r[0].1, Role::Markup);
        assert!(r.iter().any(|x| x.0 == "Two" && x.2 && x.3));

        let (r, _) = runs("> “Run,” she said.", LineState::default());
        assert_eq!(r[0], ("> ".into(), Role::Markup, false, false));
        assert_eq!(r[1].1, Role::Quote);

        let (r, _) = runs("- item", LineState::default());
        assert_eq!(r[0].0, "- ");
        assert_eq!(r[1].0, "item");
    }

    #[test]
    fn fences_carry_state() {
        let (_, s) = runs("```rust", LineState::default());
        assert!(fence_of(s).is_some());
        let (r, s2) = runs("let *x* = 1;", s);
        assert_eq!(r, [("let *x* = 1;".into(), Role::Code, false, false)]);
        assert_eq!(s2, s);
        let (_, s3) = runs("```", s2);
        assert_eq!(s3, LineState::default());
    }

    #[test]
    fn scene_breaks_and_links() {
        let (r, _) = runs("* * *", LineState::default());
        assert_eq!(r, [("* * *".into(), Role::Markup, false, false)]);

        let (r, _) = runs("See [the map](map.png) now", LineState::default());
        assert!(r.contains(&("the map".into(), Role::Link, false, false)));
        assert!(r.contains(&("](map.png)".into(), Role::Markup, false, false)));
    }

    #[test]
    fn code_delimiters_are_monospace() {
        let mut out = Vec::new();
        Markdown.highlight("the `frost` came", LineState::default(), &mut out);
        let tick = out.iter().find(|r| r.range == (4..5)).unwrap();
        assert!(tick.style.monospace && tick.style.role == Role::Markup);
        let code = out.iter().find(|r| r.range == (5..10)).unwrap();
        assert!(code.style.monospace && code.style.role == Role::Code);
    }

    #[test]
    fn indented_prose_is_not_code() {
        let (r, _) = runs("    She *waited*.", LineState::default());
        assert!(r.iter().any(|x| x.0 == "waited" && x.2));
    }
}

