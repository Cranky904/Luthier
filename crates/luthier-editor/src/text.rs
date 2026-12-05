//! The text model: a rope, a selection and an undo history.
//!
//! Everything here works in *char* indices and knows nothing about layout;
//! visual motions (up/down, visual line start/end) live in the widget layer.

use ropey::Rope;
use std::ops::Range;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self { anchor: at, head: at }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// Which rope lines an edit touched, so line caches can be spliced.
/// Lines `first..first + removed` were replaced by `first..first + inserted`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub first: usize,
    pub removed: usize,
    pub inserted: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    /// Single characters typed in a row: grouped into one undo step per word.
    Typing,
    /// Backspace/Delete presses in a row.
    Deleting,
    /// Anything else (paste, replace, cut, substitutions): its own undo step.
    Other,
}

#[derive(Debug, Clone)]
struct Record {
    start: usize,
    removed: String,
    inserted: String,
}

#[derive(Debug, Clone)]
struct Transaction {
    records: Vec<Record>,
    before: Selection,
    after: Selection,
    kind: EditKind,
    at: Instant,
}

const GROUP_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone)]
pub struct TextModel {
    rope: Rope,
    pub selection: Selection,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// Prevents the next edit from merging into the previous undo step.
    seal: bool,
    revision: u64,
    changes: Vec<Change>,
}

impl TextModel {
    pub fn new(text: &str) -> Self {
        let text = if text.contains('\r') {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.to_owned()
        };
        Self {
            rope: Rope::from_str(&text),
            selection: Selection::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            seal: false,
            revision: 0,
            changes: Vec::new(),
        }
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn len(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    /// Increases on every change to the text (including undo/redo).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    /// Text of rope line `line` without its trailing newline.
    pub fn line_text(&self, line: usize) -> String {
        let slice = self.rope.line(line);
        let mut s = slice.to_string();
        if s.ends_with('\n') {
            s.pop();
        }
        s
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_char(line)
    }

    /// Char index of the end of `line` (before its newline).
    pub fn line_end(&self, line: usize) -> usize {
        let start = self.rope.line_to_char(line);
        let slice = self.rope.line(line);
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            start + len - 1
        } else {
            start + len
        }
    }

    pub fn char_to_line(&self, c: usize) -> usize {
        self.rope.char_to_line(c.min(self.len()))
    }

    /// `(line, byte offset within the line)` for a char index.
    pub fn char_to_line_byte(&self, c: usize) -> (usize, usize) {
        let c = c.min(self.len());
        let line = self.rope.char_to_line(c);
        let start = self.rope.line_to_char(line);
        let byte = self.rope.line(line).char_to_byte(c - start);
        (line, byte)
    }

    pub fn line_byte_to_char(&self, line: usize, byte: usize) -> usize {
        let slice = self.rope.line(line);
        let byte = byte.min(slice.len_bytes());
        self.rope.line_to_char(line) + slice.byte_to_char(byte)
    }

    pub fn char_before(&self, c: usize) -> Option<char> {
        (c > 0 && c <= self.len()).then(|| self.rope.char(c - 1))
    }

    pub fn slice(&self, range: Range<usize>) -> String {
        self.rope.slice(range).to_string()
    }

    pub fn selected_text(&self) -> String {
        self.slice(self.selection.range())
    }

    // ---- editing ------------------------------------------------------

    /// Replaces `range` with `text`, records it for undo and leaves the caret
    /// after the inserted text.
    pub fn replace(&mut self, range: Range<usize>, text: &str, kind: EditKind) {
        let before = self.selection;
        let record = self.apply(range.start, range.end, text);
        let caret = record.start + record.inserted.chars().count();
        self.selection = Selection::caret(caret);
        self.push_record(record, before, kind);
    }

    /// Replaces the selection with `text`.
    pub fn insert(&mut self, text: &str, kind: EditKind) {
        let range = self.selection.range();
        self.replace(range, text, kind);
    }

    /// Several replacements as one undo step. Ranges must not overlap; they
    /// may be given in any order.
    pub fn replace_many(&mut self, mut edits: Vec<(Range<usize>, String)>) {
        if edits.is_empty() {
            return;
        }
        // Apply back to front so earlier ranges stay valid.
        edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        let before = self.selection;
        // Kept in application order: undo walks them backwards, redo forwards.
        let records: Vec<Record> = edits
            .into_iter()
            .map(|(r, t)| self.apply(r.start, r.end, &t))
            .collect();
        let caret = self.selection.head.min(self.len());
        self.selection = Selection::caret(caret);
        self.redo.clear();
        self.undo.push(Transaction {
            records,
            before,
            after: self.selection,
            kind: EditKind::Other,
            at: Instant::now(),
        });
        self.seal = true;
    }

    fn apply(&mut self, start: usize, end: usize, text: &str) -> Record {
        let len = self.len();
        let (start, end) = (start.min(len), end.min(len).max(start.min(len)));
        let first = self.rope.char_to_line(start);
        let last_old = self.rope.char_to_line(end);
        let removed = self.rope.slice(start..end).to_string();
        self.rope.remove(start..end);
        self.rope.insert(start, text);
        let last_new = self.rope.char_to_line(start + text.chars().count());
        self.changes.push(Change {
            first,
            removed: last_old - first + 1,
            inserted: last_new - first + 1,
        });
        self.revision += 1;
        Record {
            start,
            removed,
            inserted: text.to_owned(),
        }
    }

    fn push_record(&mut self, record: Record, before: Selection, kind: EditKind) {
        self.redo.clear();
        let now = Instant::now();
        let after = self.selection;

        if !self.seal
            && kind != EditKind::Other
            && let Some(last) = self.undo.last_mut()
            && last.kind == kind
            && now.duration_since(last.at) < GROUP_TIMEOUT
            && let Some(prev) = last.records.last()
        {
            let contiguous = match kind {
                EditKind::Typing => {
                    // Typing continues where the previous insert ended, and a
                    // new word (space after a non-space) starts a new step.
                    let starts_word = record.inserted.starts_with(char::is_whitespace)
                        && !prev.inserted.ends_with(char::is_whitespace);
                    record.removed.is_empty()
                        && record.start == prev.start + prev.inserted.chars().count()
                        && !starts_word
                        && !record.inserted.contains('\n')
                }
                EditKind::Deleting => {
                    record.inserted.is_empty()
                        && (record.start + record.removed.chars().count() == prev.start
                            || record.start == prev.start)
                }
                EditKind::Other => false,
            };
            if contiguous {
                last.records.push(record);
                last.after = after;
                last.at = now;
                return;
            }
        }

        self.seal = false;
        self.undo.push(Transaction {
            records: vec![record],
            before,
            after,
            kind,
            at: now,
        });
    }

    /// Ends the current undo group (e.g. after the caret moves).
    pub fn seal(&mut self) {
        self.seal = true;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(tx) = self.undo.pop() else {
            return false;
        };
        for r in tx.records.iter().rev() {
            let end = r.start + r.inserted.chars().count();
            self.apply(r.start, end, &r.removed);
        }
        self.selection = tx.before;
        self.redo.push(tx);
        self.seal = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(tx) = self.redo.pop() else {
            return false;
        };
        for r in &tx.records {
            let end = r.start + r.removed.chars().count();
            self.apply(r.start, end, &r.inserted);
        }
        self.selection = tx.after;
        self.undo.push(tx);
        self.seal = true;
        true
    }

    // ---- motions --------------------------------------------------------

    /// The char index one grapheme to the left of `c`.
    pub fn prev_grapheme(&self, c: usize) -> usize {
        if c == 0 {
            return 0;
        }
        let line = self.char_to_line(c);
        let start = self.line_start(line);
        if c == start {
            return c - 1; // across the newline
        }
        let text = self.line_text(line);
        let (_, byte) = self.char_to_line_byte(c);
        let prev_byte = text[..byte.min(text.len())]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        self.line_byte_to_char(line, prev_byte)
    }

    /// The char index one grapheme to the right of `c`.
    pub fn next_grapheme(&self, c: usize) -> usize {
        if c >= self.len() {
            return self.len();
        }
        let line = self.char_to_line(c);
        if c == self.line_end(line) {
            return c + 1; // across the newline
        }
        let text = self.line_text(line);
        let (_, byte) = self.char_to_line_byte(c);
        let next_byte = text[byte..]
            .graphemes(true)
            .next()
            .map_or(text.len(), |g| byte + g.len());
        self.line_byte_to_char(line, next_byte)
    }

    /// Start of the word at or before `c` (skipping whitespace/punctuation).
    pub fn prev_word(&self, c: usize) -> usize {
        let line = self.char_to_line(c);
        let start = self.line_start(line);
        if c == start {
            return c.saturating_sub(1);
        }
        let text = self.line_text(line);
        let (_, byte) = self.char_to_line_byte(c);
        let target = text[..byte]
            .split_word_bound_indices()
            .filter(|(_, w)| is_word(w))
            .next_back()
            .map_or(0, |(i, _)| i);
        self.line_byte_to_char(line, target)
    }

    /// End of the word at or after `c`.
    pub fn next_word(&self, c: usize) -> usize {
        let line = self.char_to_line(c);
        let end = self.line_end(line);
        if c >= end {
            return (c + 1).min(self.len());
        }
        let text = self.line_text(line);
        let (_, byte) = self.char_to_line_byte(c);
        let target = text[byte..]
            .split_word_bound_indices()
            .find(|(_, w)| is_word(w))
            .map_or(text.len(), |(i, w)| byte + i + w.len());
        self.line_byte_to_char(line, target)
    }

    /// The word (or run of non-word characters) around `c`.
    pub fn word_at(&self, c: usize) -> Range<usize> {
        let line = self.char_to_line(c);
        let text = self.line_text(line);
        let (_, byte) = self.char_to_line_byte(c);
        for (i, w) in text.split_word_bound_indices() {
            if byte >= i && byte < i + w.len() || (byte == text.len() && i + w.len() == byte) {
                return self.line_byte_to_char(line, i)..self.line_byte_to_char(line, i + w.len());
            }
        }
        c..c
    }

    /// The whole paragraph (rope line) around `c`, including its newline.
    pub fn line_range(&self, c: usize) -> Range<usize> {
        let line = self.char_to_line(c);
        let end = if line + 1 < self.line_count() {
            self.line_start(line + 1)
        } else {
            self.len()
        };
        self.line_start(line)..end
    }
}

fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_groups_by_word_and_undoes() {
        let mut t = TextModel::new("");
        for ch in "Hello world".chars() {
            t.insert(&ch.to_string(), EditKind::Typing);
        }
        assert_eq!(t.rope().to_string(), "Hello world");
        assert!(t.undo());
        assert_eq!(t.rope().to_string(), "Hello");
        assert!(t.undo());
        assert_eq!(t.rope().to_string(), "");
        assert!(t.redo());
        assert!(t.redo());
        assert_eq!(t.rope().to_string(), "Hello world");
        assert_eq!(t.selection, Selection::caret(11));
    }

    #[test]
    fn changes_track_lines() {
        let mut t = TextModel::new("a\nb\nc");
        t.selection = Selection::caret(1);
        t.insert("x\ny", EditKind::Other);
        assert_eq!(t.rope().to_string(), "ax\ny\nb\nc");
        assert_eq!(t.take_changes(), [Change { first: 0, removed: 1, inserted: 2 }]);
        t.replace(0..5, "", EditKind::Other);
        assert_eq!(t.rope().to_string(), "b\nc");
        assert_eq!(t.take_changes(), [Change { first: 0, removed: 3, inserted: 1 }]);
    }

    #[test]
    fn word_motions() {
        let t = TextModel::new("She didn't — look.\nNext");
        assert_eq!(t.next_word(0), 3);
        assert_eq!(t.next_word(3), 10); // "didn't" is one word
        assert_eq!(t.prev_word(10), 4);
        assert_eq!(t.next_word(18), 19); // line end hops the newline
        assert_eq!(t.prev_word(19), 18);
        assert_eq!(t.word_at(5), 4..10);
    }

    #[test]
    fn grapheme_motions_handle_combining_marks() {
        let t = TextModel::new("e\u{301}x");
        assert_eq!(t.next_grapheme(0), 2);
        assert_eq!(t.prev_grapheme(2), 0);
    }

    #[test]
    fn replace_many_is_one_undo_step() {
        let mut t = TextModel::new("Ana met Ana.");
        t.replace_many(vec![(0..3, "Mira".into()), (8..11, "Mira".into())]);
        assert_eq!(t.rope().to_string(), "Mira met Mira.");
        t.undo();
        assert_eq!(t.rope().to_string(), "Ana met Ana.");
        t.redo();
        assert_eq!(t.rope().to_string(), "Mira met Mira.");
    }

    #[test]
    fn crlf_is_normalised() {
        let t = TextModel::new("a\r\nb");
        assert_eq!(t.rope().to_string(), "a\nb");
    }
}
