//! Luthier's text editor: a rope-backed, paragraph-cached editing widget
//! for iced, with a pluggable [`Syntax`] layer.

mod appearance;
mod commands;
mod content;
mod search;
pub mod syntax;
pub mod text;
mod widget;

pub use appearance::{Appearance, Colors};
pub use content::Content;
pub use search::SearchQuery;
pub use syntax::{LineState, PlainText, Role, Style, StyleRun, Syntax};
pub use text::Selection;
pub use widget::{Editor, EditorEvent, editor};

/// Timing helpers for `examples/bench.rs` (not part of the stable API).
#[doc(hidden)]
pub mod bench {
    use crate::{Appearance, Content, commands::Motion};
    use std::time::{Duration, Instant};

    pub fn run(content: &Content, appearance: Appearance) -> Vec<(&'static str, Duration)> {
        let mut out = Vec::new();
        let mut inner = content.0.borrow_mut();
        inner.set_geometry(&appearance, 680.0, 900.0);

        // First screen: shape the paragraphs a draw would touch.
        let t = Instant::now();
        let mut y = 0.0;
        let mut line = 0;
        while y < 900.0 && line < inner.blocks.len() {
            y += inner.layout(line);
            line += 1;
        }
        out.push(("first screen layout", t.elapsed()));

        // Jump to the middle and type 200 characters, re-laying out the
        // visible screen after each keystroke like a frame would.
        let middle = inner.text.len() / 2;
        inner.text.selection = crate::Selection::caret(middle);
        inner.reveal_caret();
        let t = Instant::now();
        let mut worst = Duration::ZERO;
        for i in 0..200 {
            let k = Instant::now();
            inner.type_text(if i % 6 == 5 { " " } else { "x" }, true);
            inner.reveal_caret();
            let (mut y, mut l) = (-inner.scroll.offset, inner.scroll.line);
            while y < 900.0 && l < inner.blocks.len() {
                y += inner.layout(l);
                l += 1;
            }
            worst = worst.max(k.elapsed());
        }
        out.push(("200 keystrokes mid-document (total)", t.elapsed()));
        out.push(("worst single keystroke", worst));

        let t = Instant::now();
        for _ in 0..100 {
            inner.move_caret(Motion::Down, false);
        }
        out.push(("100× arrow down", t.elapsed()));

        let t = Instant::now();
        for _ in 0..20 {
            inner.move_caret(Motion::PageDown, false);
        }
        out.push(("20× page down", t.elapsed()));

        let t = Instant::now();
        inner.move_caret(Motion::DocEnd, false);
        inner.reveal_caret();
        out.push(("jump to end", t.elapsed()));

        let t = Instant::now();
        let n = content_word_count(&inner);
        out.push(("word count (sum of cached)", t.elapsed()));
        let _ = n;

        let t = Instant::now();
        inner.text.undo();
        inner.after_edit();
        out.push(("undo", t.elapsed()));

        let t = Instant::now();
        inner.set_geometry(&appearance, 600.0, 900.0);
        let (mut y, mut l) = (-inner.scroll.offset, inner.scroll.line);
        while y < 900.0 && l < inner.blocks.len() {
            y += inner.layout(l);
            l += 1;
        }
        out.push(("window resize (relayout screen)", t.elapsed()));
        out
    }

    fn content_word_count(inner: &crate::content::Inner) -> usize {
        inner.blocks.iter().map(|b| b.words).sum()
    }
}
