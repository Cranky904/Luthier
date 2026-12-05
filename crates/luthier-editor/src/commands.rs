//! Editing commands, shared by keyboard handling and the public API.

use crate::content::Inner;
use crate::text::{EditKind, Selection};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    DocStart,
    DocEnd,
    PageUp,
    PageDown,
}

impl Motion {
    fn is_vertical(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::PageUp | Self::PageDown)
    }
}

/// Characters after which a quote opens rather than closes.
fn opens_quote(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => c.is_whitespace() || "([{“‘—–-/".contains(c),
    }
}

impl Inner {
    pub fn move_caret(&mut self, motion: Motion, select: bool) {
        if !motion.is_vertical() {
            self.preferred_x = None;
        }
        let sel = self.text.selection;
        let head = sel.head;

        // Collapsing a selection with plain left/right goes to its edge.
        if !select && !sel.is_empty() {
            match motion {
                Motion::Left => {
                    self.text.selection = Selection::caret(sel.range().start);
                    return self.after_motion();
                }
                Motion::Right => {
                    self.text.selection = Selection::caret(sel.range().end);
                    return self.after_motion();
                }
                _ => {}
            }
        }

        let target = match motion {
            Motion::Left => self.text.prev_grapheme(head),
            Motion::Right => self.text.next_grapheme(head),
            Motion::WordLeft => self.text.prev_word(head),
            Motion::WordRight => self.text.next_word(head),
            Motion::Up => self.vertical(head, -1),
            Motion::Down => self.vertical(head, 1),
            Motion::LineStart => self.visual_line_edge(head, false),
            Motion::LineEnd => self.visual_line_edge(head, true),
            Motion::DocStart => 0,
            Motion::DocEnd => self.text.len(),
            Motion::PageUp => self.page(head, -1),
            Motion::PageDown => self.page(head, 1),
        };

        self.text.selection = if select {
            Selection::new(sel.anchor, target)
        } else {
            Selection::caret(target)
        };
        self.after_motion();
    }

    fn after_motion(&mut self) {
        self.text.seal();
        self.reveal = true;
    }

    pub fn set_selection(&mut self, selection: Selection) {
        self.text.selection = selection;
        self.preferred_x = None;
        self.text.seal();
    }

    /// Types `s` at the caret. With `smart`, straight quotes become curly,
    /// `--` an em dash and `...` an ellipsis; each substitution is its own undo
    /// step, so Ctrl+Z right after brings the literal characters back.
    pub fn type_text(&mut self, s: &str, smart: bool) {
        self.preferred_x = None;
        self.text.insert(s, EditKind::Typing);

        if smart && s.chars().count() == 1 {
            let c = s.chars().next().expect("one char");
            let head = self.text.selection.head;
            let before = |n: usize| (head >= n).then(|| self.text.slice(head - n..head));
            let substitution = match c {
                '"' => {
                    let prev = (head >= 2).then(|| self.text.char_before(head - 1)).flatten();
                    Some((1, if opens_quote(prev) { "“" } else { "”" }))
                }
                '\'' => {
                    let prev = (head >= 2).then(|| self.text.char_before(head - 1)).flatten();
                    Some((1, if opens_quote(prev) { "‘" } else { "’" }))
                }
                '-' if before(2).as_deref() == Some("--") => Some((2, "—")),
                '.' if before(3).as_deref() == Some("...") => Some((3, "…")),
                _ => None,
            };
            if let Some((len, with)) = substitution {
                self.text.seal();
                self.text.replace(head - len..head, with, EditKind::Other);
                self.text.seal();
            }
        }
        self.after_edit();
    }

    pub fn enter(&mut self) {
        self.preferred_x = None;
        self.text.insert("\n", EditKind::Other);
        self.after_edit();
    }

    pub fn backspace(&mut self, word: bool) {
        self.preferred_x = None;
        let sel = self.text.selection;
        if !sel.is_empty() {
            self.text.replace(sel.range(), "", EditKind::Other);
        } else {
            let head = sel.head;
            let target = if word { self.text.prev_word(head) } else { self.text.prev_grapheme(head) };
            if target == head {
                return;
            }
            self.text.replace(target..head, "", EditKind::Deleting);
        }
        self.after_edit();
    }

    pub fn delete(&mut self, word: bool) {
        self.preferred_x = None;
        let sel = self.text.selection;
        if !sel.is_empty() {
            self.text.replace(sel.range(), "", EditKind::Other);
        } else {
            let head = sel.head;
            let target = if word { self.text.next_word(head) } else { self.text.next_grapheme(head) };
            if target == head {
                return;
            }
            self.text.replace(head..target, "", EditKind::Deleting);
            self.text.selection = Selection::caret(head);
        }
        self.after_edit();
    }

    pub fn paste(&mut self, s: &str) {
        self.preferred_x = None;
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        self.text.insert(&s, EditKind::Other);
        self.text.seal();
        self.after_edit();
    }

    /// Removes and returns the selection.
    pub fn cut(&mut self) -> Option<String> {
        let sel = self.text.selection;
        if sel.is_empty() {
            return None;
        }
        let s = self.text.selected_text();
        self.text.replace(sel.range(), "", EditKind::Other);
        self.text.seal();
        self.after_edit();
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Content, syntax::PlainText};

    fn typed(input: &str) -> Content {
        let c = Content::new("", Box::new(PlainText));
        {
            let mut inner = c.0.borrow_mut();
            for ch in input.chars() {
                inner.type_text(&ch.to_string(), true);
            }
        }
        c
    }

    #[test]
    fn smart_typography() {
        assert_eq!(typed("\"Hi,\" she said -- 'twas Ana's...").text(), "“Hi,” she said — ‘twas Ana’s…");
    }

    #[test]
    fn undo_after_substitution_restores_literal() {
        let c = typed("a--");
        assert_eq!(c.text(), "a—");
        c.undo();
        assert_eq!(c.text(), "a--");
    }

    #[test]
    fn word_counts_track_edits() {
        let c = Content::new("one two\nthree", Box::new(PlainText));
        assert_eq!(c.word_count(), 3);
        {
            let mut inner = c.0.borrow_mut();
            inner.text.selection = crate::Selection::caret(3);
            inner.type_text(" and a half", false);
        }
        assert_eq!(c.word_count(), 6);
        c.undo();
        assert_eq!(c.word_count(), 3);
    }
}
