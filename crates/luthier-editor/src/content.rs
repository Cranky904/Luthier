//! [`Content`]: the document plus its per-paragraph caches.
//!
//! Performance model:
//! - every rope line (paragraph) has a [`Block`] with its style runs, word
//!   count and (lazily) a shaped [`Paragraph`];
//! - edits splice only the touched blocks and re-highlight until the syntax
//!   state stabilises;
//! - only paragraphs that are on screen (or that the caret moves through) are
//!   ever shaped; the rest use estimated heights;
//! - scrolling is anchored to a paragraph, so estimates turning into real
//!   heights above the viewport never make the text jump.

use crate::appearance::Appearance;
use crate::search::{Search, SearchQuery};
use crate::syntax::{self, LineState, StyleRun, Syntax};
use crate::text::{EditKind, Selection, TextModel};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{self, Paragraph as _, Span};
use iced::alignment;
use iced::{Pixels, Size};
use std::cell::RefCell;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) struct Block {
    pub state_out: LineState,
    pub runs: Vec<StyleRun>,
    pub words: usize,
    pub chars: usize,
    pub paragraph: Option<Paragraph>,
    /// Real height when `paragraph` is set, otherwise `None` (estimate).
    pub height: Option<f32>,
    valid: bool,
}

impl Block {
    fn dirty() -> Self {
        Self {
            state_out: LineState::default(),
            runs: Vec::new(),
            words: 0,
            chars: 0,
            paragraph: None,
            height: None,
            valid: false,
        }
    }
}

/// Scroll position, anchored to a paragraph.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Scroll {
    pub line: usize,
    /// Distance from the top of `line` to the top of the viewport.
    pub offset: f32,
}

/// Caret geometry inside one paragraph.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Caret {
    pub x: f32,
    pub top: f32,
    pub height: f32,
    pub run: usize,
}

pub(crate) struct Inner {
    pub text: TextModel,
    syntax: Box<dyn Syntax>,
    pub blocks: Vec<Block>,
    pub scroll: Scroll,
    /// Width of the text column and height of the viewport, from layout.
    pub width: f32,
    pub viewport_height: f32,
    pub appearance: Appearance,
    pub reveal: bool,
    pub preferred_x: Option<f32>,
    pub search: Option<Search>,
    /// Whether the editor has keyboard focus (app-controlled, so opening the
    /// find bar can take focus away).
    pub focused: bool,
    pub modifiers: iced::keyboard::Modifiers,
    scratch: Vec<StyleRun>,
}

/// A document being edited. Cheap to query; owned by the application and
/// borrowed by the [`crate::Editor`] widget.
pub struct Content(pub(crate) RefCell<Inner>);

impl Content {
    pub fn new(text: &str, syntax: Box<dyn Syntax>) -> Self {
        let text = TextModel::new(text);
        let blocks = (0..text.line_count()).map(|_| Block::dirty()).collect();
        let mut inner = Inner {
            text,
            syntax,
            blocks,
            scroll: Scroll::default(),
            width: 0.0,
            viewport_height: 0.0,
            appearance: Appearance::default(),
            reveal: false,
            preferred_x: None,
            search: None,
            focused: true,
            modifiers: iced::keyboard::Modifiers::default(),
            scratch: Vec::new(),
        };
        inner.rehighlight(0, usize::MAX);
        Self(RefCell::new(inner))
    }

    pub fn text(&self) -> String {
        self.0.borrow().text.rope().to_string()
    }

    pub fn revision(&self) -> u64 {
        self.0.borrow().text.revision()
    }

    pub fn word_count(&self) -> usize {
        self.0.borrow().blocks.iter().map(|b| b.words).sum()
    }

    pub fn char_count(&self) -> usize {
        self.0.borrow().text.len()
    }

    pub fn selection(&self) -> Selection {
        self.0.borrow().text.selection
    }

    pub fn selected_text(&self) -> String {
        self.0.borrow().text.selected_text()
    }

    /// Words in the current selection (0 when nothing is selected).
    pub fn selection_word_count(&self) -> usize {
        let inner = self.0.borrow();
        if inner.text.selection.is_empty() {
            0
        } else {
            inner.text.selected_text().unicode_words().count()
        }
    }

    /// 1-based paragraph number of the caret.
    pub fn caret_paragraph(&self) -> usize {
        let inner = self.0.borrow();
        inner.text.char_to_line(inner.text.selection.head) + 1
    }

    pub fn set_syntax(&self, syntax: Box<dyn Syntax>) {
        let mut inner = self.0.borrow_mut();
        inner.syntax = syntax;
        for b in &mut inner.blocks {
            *b = Block::dirty();
        }
        inner.rehighlight(0, usize::MAX);
    }

    pub fn undo(&self) {
        let mut inner = self.0.borrow_mut();
        if inner.text.undo() {
            inner.after_edit();
        }
    }

    pub fn redo(&self) {
        let mut inner = self.0.borrow_mut();
        if inner.text.redo() {
            inner.after_edit();
        }
    }

    pub fn select_all(&self) {
        let mut inner = self.0.borrow_mut();
        let len = inner.text.len();
        inner.text.selection = Selection::new(0, len);
    }

    pub fn is_focused(&self) -> bool {
        self.0.borrow().focused
    }

    /// Gives or takes keyboard focus.
    pub fn set_focused(&self, focused: bool) {
        self.0.borrow_mut().focused = focused;
    }

    /// Scrolls so the caret is visible on the next draw.
    pub fn reveal_caret(&self) {
        self.0.borrow_mut().reveal = true;
    }

    // ---- search ---------------------------------------------------------

    /// Sets (or clears) the search query. Returns an error message for an
    /// invalid regex.
    pub fn set_search(&self, query: Option<SearchQuery>) -> Result<(), String> {
        let mut inner = self.0.borrow_mut();
        match query {
            None => {
                inner.search = None;
                Ok(())
            }
            Some(q) => {
                let mut search = Search::new(q)?;
                search.refresh(&inner.text);
                let caret = inner.text.selection.range().start;
                search.current = search.matches.iter().position(|m| m.start >= caret);
                inner.search = Some(search);
                Ok(())
            }
        }
    }

    /// `(current match, total matches)`; current is 1-based, 0 if none.
    pub fn search_status(&self) -> (usize, usize) {
        let mut inner = self.0.borrow_mut();
        let Inner { search, text, .. } = &mut *inner;
        match search {
            Some(s) => {
                s.refresh(text);
                (s.current.map_or(0, |c| c + 1), s.matches.len())
            }
            None => (0, 0),
        }
    }

    /// Selects the first match at or after the selection start. Used while
    /// typing in the find bar, so the current match stays put as the query
    /// grows.
    pub fn find_incremental(&self) {
        let mut inner = self.0.borrow_mut();
        let Inner { search, text, .. } = &mut *inner;
        let Some(s) = search else { return };
        s.refresh(text);
        if s.matches.is_empty() {
            s.current = None;
            return;
        }
        let from = text.selection.range().start;
        let index = s.matches.iter().position(|m| m.start >= from).unwrap_or(0);
        s.current = Some(index);
        let m = s.matches[index].clone();
        text.selection = Selection::new(m.start, m.end);
        text.seal();
        inner.reveal = true;
        inner.preferred_x = None;
    }

    /// Selects the next (or previous) match and scrolls to it.
    pub fn find_next(&self, forward: bool) {
        let mut inner = self.0.borrow_mut();
        let Inner { search, text, .. } = &mut *inner;
        let Some(s) = search else { return };
        s.refresh(text);
        if s.matches.is_empty() {
            return;
        }
        let sel = text.selection.range();
        let n = s.matches.len();
        let index = if forward {
            s.matches
                .iter()
                .position(|m| m.start >= sel.end && m != &sel)
                .or_else(|| s.matches.iter().position(|m| m.start > sel.start))
                .unwrap_or(0)
        } else {
            s.matches
                .iter()
                .rposition(|m| m.end <= sel.start && m != &sel)
                .unwrap_or(n - 1)
        };
        s.current = Some(index);
        let m = s.matches[index].clone();
        text.selection = Selection::new(m.start, m.end);
        text.seal();
        inner.reveal = true;
        inner.preferred_x = None;
    }

    /// Replaces the selected match (if the selection is one) and moves on.
    pub fn replace_current(&self, replacement: &str) {
        {
            let mut inner = self.0.borrow_mut();
            let Inner { search, text, .. } = &mut *inner;
            let Some(s) = search else { return };
            s.refresh(text);
            let sel = text.selection.range();
            if let Some(m) = s.matches.iter().find(|m| **m == sel).cloned() {
                let with = s.replacement_for(text, &m, replacement);
                text.replace(m, &with, EditKind::Other);
                text.seal();
                inner.after_edit();
            }
        }
        self.find_next(true);
    }

    /// Replaces every match as a single undo step. Returns how many.
    pub fn replace_all(&self, replacement: &str) -> usize {
        let mut inner = self.0.borrow_mut();
        let Inner { search, text, .. } = &mut *inner;
        let Some(s) = search else { return 0 };
        s.refresh(text);
        let edits: Vec<(Range<usize>, String)> = s
            .matches
            .iter()
            .map(|m| (m.clone(), s.replacement_for(text, m, replacement)))
            .collect();
        let n = edits.len();
        text.replace_many(edits);
        inner.after_edit();
        n
    }
}

impl Inner {
    /// Splices caches after text edits and keeps the scroll anchor stable.
    pub fn after_edit(&mut self) {
        for change in self.text.take_changes() {
            let end = (change.first + change.removed).min(self.blocks.len());
            self.blocks
                .splice(change.first..end, (0..change.inserted).map(|_| Block::dirty()));

            if change.first < self.scroll.line {
                if self.scroll.line < change.first + change.removed {
                    self.scroll = Scroll { line: change.first, offset: 0.0 };
                } else {
                    self.scroll.line = self.scroll.line + change.inserted - change.removed;
                }
            }
            self.rehighlight(change.first, change.first + change.inserted);
        }
        self.scroll.line = self.scroll.line.min(self.blocks.len().saturating_sub(1));
        self.reveal = true;
    }

    /// Re-highlights from `first`, at least up to `min_end`, then until the
    /// outgoing state matches the cached one.
    fn rehighlight(&mut self, first: usize, min_end: usize) {
        let mut state = if first == 0 {
            LineState::default()
        } else {
            self.blocks[first - 1].state_out
        };
        let mut raw = Vec::new();
        let mut line = first;
        while line < self.blocks.len() {
            let text = self.text.line_text(line);
            raw.clear();
            let out = self.syntax.highlight(&text, state, &mut raw);
            syntax::normalize(&raw, text.len(), &mut self.scratch);

            let block = &mut self.blocks[line];
            let was_valid = block.valid;
            let old_out = block.state_out;
            if !was_valid || block.runs != self.scratch {
                std::mem::swap(&mut block.runs, &mut self.scratch);
                block.paragraph = None;
                block.height = None;
            }
            if !was_valid {
                block.words = text.unicode_words().count();
                block.chars = text.chars().count();
            }
            block.state_out = out;
            block.valid = true;

            line += 1;
            if line >= min_end && was_valid && old_out == out {
                break;
            }
            state = out;
        }
    }

    /// Drops all shaped paragraphs (after a width or appearance change).
    pub fn invalidate_layout(&mut self) {
        for b in &mut self.blocks {
            b.paragraph = None;
            b.height = None;
        }
    }

    pub fn set_geometry(&mut self, appearance: &Appearance, width: f32, height: f32) {
        if self.appearance != *appearance || (self.width - width).abs() > 0.5 {
            self.appearance = *appearance;
            self.width = width;
            self.invalidate_layout();
        }
        self.viewport_height = height;
    }

    fn estimate(&self, line: usize) -> f32 {
        let a = &self.appearance;
        let b = &self.blocks[line];
        let scale = b
            .runs
            .first()
            .map_or(1.0, |r| Appearance::heading_scale(r.style.heading));
        let chars_per_line = (self.width / (a.size * scale * 0.48)).max(1.0);
        let lines = (b.chars as f32 / chars_per_line).ceil().max(1.0);
        lines * a.line_px() * scale
    }

    /// Height of a paragraph: real if shaped, estimated otherwise.
    pub fn height(&self, line: usize) -> f32 {
        self.blocks[line].height.unwrap_or_else(|| self.estimate(line))
    }

    /// Shapes paragraph `line` if needed and returns its real height.
    pub fn layout(&mut self, line: usize) -> f32 {
        if let Some(h) = self.blocks[line].height {
            return h;
        }
        let a = self.appearance;
        let text = self.text.line_text(line);
        let block = &mut self.blocks[line];

        let spans: Vec<Span<'_, (), iced::Font>> = if text.is_empty() {
            vec![Span::new("")]
        } else {
            block
                .runs
                .iter()
                .map(|run| Span {
                    text: text[run.range.clone()].into(),
                    size: a.size_for(&run.style).map(Pixels),
                    line_height: None,
                    font: Some(a.font_for(&run.style)),
                    color: Some(a.color_for(&run.style)),
                    link: None,
                    highlight: None,
                    padding: iced::Padding::ZERO,
                    underline: run.style.underline,
                    strikethrough: run.style.strikethrough,
                })
                .collect()
        };

        let paragraph = Paragraph::with_spans(text::Text {
            content: spans.as_slice(),
            bounds: Size::new(self.width.max(1.0), f32::INFINITY),
            size: Pixels(a.size),
            line_height: text::LineHeight::Relative(a.line_height),
            font: a.font,
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::WordOrGlyph,
        });

        let height = paragraph
            .buffer()
            .layout_runs()
            .last()
            .map_or(a.line_px(), |r| r.line_top + r.line_height)
            .max(1.0);
        block.paragraph = Some(paragraph);
        block.height = Some(height);
        height
    }

    pub fn paragraph(&mut self, line: usize) -> &Paragraph {
        self.layout(line);
        self.blocks[line].paragraph.as_ref().expect("laid out")
    }

    /// Caret geometry for byte `byte` of paragraph `line`.
    pub fn caret_in(&mut self, line: usize, byte: usize) -> Caret {
        let line_px = self.appearance.line_px();
        let p = self.paragraph(line);
        caret_geometry(p, byte).unwrap_or(Caret { x: 0.0, top: 0.0, height: line_px, run: 0 })
    }

    /// Byte offset within paragraph `line` closest to `(x, y)` (paragraph
    /// coordinates).
    pub fn hit_in(&mut self, line: usize, x: f32, y: f32) -> usize {
        let len = self.text.line_text(line).len();
        let p = self.paragraph(line);
        let buffer = p.buffer();
        if let Some(last) = buffer.layout_runs().last()
            && y >= last.line_top + last.line_height
        {
            // Below the last visual line: clamp into it.
            return buffer
                .hit(x, last.line_top + last.line_height / 2.0)
                .map_or(len, |c| c.index.min(len));
        }
        buffer.hit(x, y.max(0.0)).map_or(len, |c| c.index.min(len))
    }

    /// Visual lines (top, height, start byte, end byte) of paragraph `line`.
    pub fn visual_lines(&mut self, line: usize) -> Vec<(f32, f32, usize, usize)> {
        let p = self.paragraph(line);
        p.buffer()
            .layout_runs()
            .map(|run| {
                let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
                let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
                (run.line_top, run.line_height, start, end)
            })
            .collect()
    }

    // ---- scrolling ------------------------------------------------------

    /// Moves the anchor so `offset` lies within the anchor paragraph, then
    /// keeps the view from scrolling above the top or too far past the end.
    pub fn normalize_scroll(&mut self) {
        let n = self.blocks.len();
        if n == 0 {
            self.scroll = Scroll::default();
            return;
        }
        self.scroll.line = self.scroll.line.min(n - 1);
        loop {
            if self.scroll.offset < 0.0 {
                if self.scroll.line == 0 {
                    self.scroll.offset = 0.0;
                    break;
                }
                self.scroll.line -= 1;
                self.scroll.offset += self.layout(self.scroll.line);
            } else {
                let h = self.layout(self.scroll.line);
                if self.scroll.offset >= h && self.scroll.line + 1 < n {
                    self.scroll.offset -= h;
                    self.scroll.line += 1;
                } else {
                    break;
                }
            }
        }

        // Allow scrolling until the last line sits in the middle of the view.
        let limit = self.viewport_height * 0.5;
        let mut below = -self.scroll.offset;
        let mut line = self.scroll.line;
        while line < n && below < limit {
            below += self.layout(line);
            line += 1;
        }
        if below < limit && !(self.scroll.line == 0 && self.scroll.offset == 0.0) {
            self.scroll.offset -= limit - below;
            if self.scroll.offset < 0.0 {
                self.normalize_scroll_up();
            }
        }
    }

    fn normalize_scroll_up(&mut self) {
        while self.scroll.offset < 0.0 {
            if self.scroll.line == 0 {
                self.scroll.offset = 0.0;
                return;
            }
            self.scroll.line -= 1;
            self.scroll.offset += self.layout(self.scroll.line);
        }
    }

    pub fn scroll_by(&mut self, dy: f32) {
        self.scroll.offset += dy;
        self.normalize_scroll();
    }

    /// Screen y (relative to the text area top) of the top of `line`, if it
    /// is within `max_distance` of the anchor.
    pub fn line_y(&mut self, line: usize, max_distance: f32) -> Option<f32> {
        let mut y = -self.scroll.offset;
        if line >= self.scroll.line {
            for l in self.scroll.line..line {
                y += self.layout(l);
                if y > max_distance {
                    return None;
                }
            }
        } else {
            for l in (line..self.scroll.line).rev() {
                y -= self.layout(l);
                if y < -max_distance {
                    return None;
                }
            }
        }
        Some(y)
    }

    /// Scrolls the minimum amount needed to show the caret.
    pub fn reveal_caret(&mut self) {
        self.reveal = false;
        if self.blocks.is_empty() || self.viewport_height <= 0.0 || self.width <= 0.0 {
            return;
        }
        let (line, byte) = self.text.char_to_line_byte(self.text.selection.head);
        let caret = self.caret_in(line, byte);
        let margin = (self.appearance.line_px() * 2.0).min(self.viewport_height / 4.0);
        let view = self.viewport_height;

        match self.line_y(line, view * 2.0) {
            Some(y) if y + caret.top < margin => {
                self.scroll_by(y + caret.top - margin);
            }
            Some(y) if y + caret.top + caret.height > view - margin => {
                self.scroll_by(y + caret.top + caret.height - (view - margin));
            }
            Some(_) => {}
            None => {
                // Far away: jump, putting the caret a third of the way down.
                self.scroll = Scroll { line, offset: caret.top - view / 3.0 };
                self.normalize_scroll();
            }
        }
    }

    /// `(position, total)` in approximate pixels, for the scrollbar.
    pub fn scroll_metrics(&self) -> (f32, f32) {
        let mut before = 0.0;
        let mut total = 0.0;
        for line in 0..self.blocks.len() {
            let h = self.height(line);
            if line < self.scroll.line {
                before += h;
            }
            total += h;
        }
        (before + self.scroll.offset, total)
    }

    /// Jumps to an approximate absolute position (scrollbar dragging).
    pub fn scroll_to_fraction(&mut self, fraction: f32) {
        let (_, total) = self.scroll_metrics();
        let mut target = fraction.clamp(0.0, 1.0) * total;
        let mut line = 0;
        while line + 1 < self.blocks.len() {
            let h = self.height(line);
            if target < h {
                break;
            }
            target -= h;
            line += 1;
        }
        self.scroll = Scroll { line, offset: target };
        self.normalize_scroll();
    }

    /// Converts a point relative to the text area into a char index.
    pub fn hit(&mut self, x: f32, y: f32) -> usize {
        let n = self.blocks.len();
        let mut top = -self.scroll.offset;
        let mut line = self.scroll.line;
        if y < top {
            // Above the anchor: walk up.
            while line > 0 && y < top {
                line -= 1;
                top -= self.layout(line);
            }
        } else {
            while line + 1 < n {
                let h = self.layout(line);
                if y < top + h {
                    break;
                }
                top += h;
                line += 1;
            }
        }
        let byte = self.hit_in(line, x, y - top);
        self.text.line_byte_to_char(line, byte)
    }

    // ---- caret motions that need layout ----------------------------------

    /// One visual line up (`-1`) or down (`+1`) from `from`.
    pub fn vertical(&mut self, from: usize, dir: i32) -> usize {
        let (line, byte) = self.text.char_to_line_byte(from);
        let caret = self.caret_in(line, byte);
        let x = *self.preferred_x.get_or_insert(caret.x);
        let lines = self.visual_lines(line);

        let (target_line, run) = if dir < 0 {
            if caret.run > 0 {
                (line, caret.run - 1)
            } else if line > 0 {
                let prev = self.visual_lines(line - 1).len().saturating_sub(1);
                (line - 1, prev)
            } else {
                return 0;
            }
        } else if caret.run + 1 < lines.len() {
            (line, caret.run + 1)
        } else if line + 1 < self.blocks.len() {
            (line + 1, 0)
        } else {
            return self.text.len();
        };

        let target_lines = self.visual_lines(target_line);
        let (top, height, ..) = target_lines
            .get(run)
            .copied()
            .unwrap_or((0.0, self.appearance.line_px(), 0, 0));
        let byte = self.hit_in(target_line, x, top + height / 2.0);
        self.text.line_byte_to_char(target_line, byte)
    }

    /// Start or end of the visual line containing `from`.
    pub fn visual_line_edge(&mut self, from: usize, end: bool) -> usize {
        let (line, byte) = self.text.char_to_line_byte(from);
        let caret = self.caret_in(line, byte);
        let lines = self.visual_lines(line);
        let Some(&(_, _, start, stop)) = lines.get(caret.run) else {
            return from;
        };
        if !end {
            return self.text.line_byte_to_char(line, start);
        }
        let is_last = caret.run + 1 >= lines.len();
        let text = self.text.line_text(line);
        let mut stop = stop.min(text.len());
        if !is_last {
            // Stay before the space where the line wrapped.
            while stop > start && text[..stop].ends_with(char::is_whitespace) {
                stop = text[..stop].char_indices().next_back().map_or(start, |(i, _)| i);
            }
        }
        self.text.line_byte_to_char(line, stop)
    }

    /// Page up/down: scroll by a viewport and keep the caret at the same
    /// screen height.
    pub fn page(&mut self, from: usize, dir: i32) -> usize {
        let view = self.viewport_height;
        let (line, byte) = self.text.char_to_line_byte(from);
        let caret = self.caret_in(line, byte);
        let x = *self.preferred_x.get_or_insert(caret.x);
        let screen_y = self
            .line_y(line, view * 2.0)
            .map_or(view / 3.0, |y| y + caret.top + caret.height / 2.0)
            .clamp(0.0, view.max(0.0));
        self.scroll_by(dir as f32 * (view - self.appearance.line_px() * 2.0).max(view / 2.0));
        self.hit(x, screen_y)
    }
}

/// Finds where the caret for `byte` sits in a shaped paragraph.
pub(crate) fn caret_geometry(p: &Paragraph, byte: usize) -> Option<Caret> {
    let mut end_of_run: Option<Caret> = None;
    for (i, run) in p.buffer().layout_runs().enumerate() {
        let Some(first) = run.glyphs.first() else {
            if end_of_run.is_none() {
                end_of_run = Some(Caret { x: 0.0, top: run.line_top, height: run.line_height, run: i });
            }
            continue;
        };
        for g in run.glyphs {
            if byte >= g.start && byte < g.end {
                let rtl = g.level.is_rtl();
                // Ligatures cover several chars: interpolate inside the glyph.
                let frac = if g.end > g.start {
                    (byte - g.start) as f32 / (g.end - g.start) as f32
                } else {
                    0.0
                };
                let x = if rtl { g.x + g.w * (1.0 - frac) } else { g.x + g.w * frac };
                return Some(Caret { x, top: run.line_top, height: run.line_height, run: i });
            }
        }
        let last = run.glyphs.iter().max_by_key(|g| g.end).unwrap_or(first);
        // Remember the end of this run: it is the answer if `byte` is the
        // paragraph end, and the fallback for anything unexpected.
        if byte >= last.end || end_of_run.is_none() {
            end_of_run = Some(Caret { x: last.x + last.w, top: run.line_top, height: run.line_height, run: i });
        }
    }
    end_of_run
}
