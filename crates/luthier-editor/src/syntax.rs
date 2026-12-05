//! The pluggable syntax layer. A [`Syntax`] turns one paragraph (rope line)
//! into styled runs; Markdown and Purfle are separate implementations.
//!
//! Highlighting is incremental: each line receives the state left by the line
//! before it, and re-highlighting after an edit stops as soon as a line's
//! outgoing state matches what was cached. So an edit usually re-parses one
//! paragraph no matter how long the document is.

use std::ops::Range;

/// Opaque state carried from one line to the next (e.g. "inside a fenced
/// code block"). Syntaxes decide what the bits mean.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct LineState(pub u64);

/// What a piece of text *is*; the editor's theme decides how that looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Role {
    #[default]
    Text,
    /// Syntax characters (`*`, `#`, `>`…). Dimmed in source mode; hidden
    /// in live mode unless the caret is in the paragraph.
    Markup,
    Quote,
    Link,
    Code,
    /// Secondary text such as link targets or comments.
    Muted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub role: Role,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub underline: bool,
    /// Use the monospace font (code and its delimiters).
    pub monospace: bool,
    /// Heading level 1–6, or 0 for body text. Scales the font size.
    pub heading: u8,
}

impl Style {
    pub fn role(role: Role) -> Self {
        Self { role, ..Self::default() }
    }
}

/// A styled byte range within one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleRun {
    pub range: Range<usize>,
    pub style: Style,
}

pub trait Syntax: Send + Sync {
    /// Highlights `line` (without its newline), appending runs to `out` in
    /// order. Gaps between runs are treated as plain text. Returns the state
    /// for the next line.
    fn highlight(&self, line: &str, state: LineState, out: &mut Vec<StyleRun>) -> LineState;
}

/// No styling at all.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlainText;

impl Syntax for PlainText {
    fn highlight(&self, _line: &str, state: LineState, _out: &mut Vec<StyleRun>) -> LineState {
        state
    }
}

/// Fills gaps so the runs cover `0..len` exactly, merging nothing. Runs that
/// overlap or go out of bounds are clipped.
pub fn normalize(runs: &[StyleRun], len: usize, out: &mut Vec<StyleRun>) {
    out.clear();
    let mut pos = 0;
    for run in runs {
        let start = run.range.start.max(pos).min(len);
        let end = run.range.end.min(len);
        if start > pos {
            out.push(StyleRun { range: pos..start, style: Style::default() });
        }
        if end > start {
            out.push(StyleRun { range: start..end, style: run.style });
            pos = end;
        }
    }
    if pos < len {
        out.push(StyleRun { range: pos..len, style: Style::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_fills_gaps_and_clips() {
        let runs = vec![
            StyleRun { range: 2..4, style: Style::role(Role::Markup) },
            StyleRun { range: 3..9, style: Style::role(Role::Code) },
        ];
        let mut out = Vec::new();
        normalize(&runs, 6, &mut out);
        let ranges: Vec<_> = out.iter().map(|r| r.range.clone()).collect();
        assert_eq!(ranges, [0..2, 2..4, 4..6]);
        assert_eq!(out[2].style.role, Role::Code);
    }
}
