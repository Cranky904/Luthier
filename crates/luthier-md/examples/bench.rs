//! Headless timing of the hot paths on a large document.
//! `cargo run --release -p luthier-md --example bench -- path/to/file.md`

use luthier_editor::{Appearance, Content, PlainText};
use luthier_md::Markdown;
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("usage: bench <file>");
    let text = std::fs::read_to_string(&path).expect("read file");
    println!("{} bytes, {} words", text.len(), text.split_whitespace().count());

    for (name, markdown) in [("plain text", false), ("markdown", true)] {
        println!("\n== {name} ==");
        let t = Instant::now();
        let content = if markdown {
            Content::new(&text, Box::new(Markdown))
        } else {
            Content::new(&text, Box::new(PlainText))
        };
        println!("load + highlight all paragraphs: {:?}", t.elapsed());
        for (label, d) in luthier_editor::bench::run(&content, Appearance::default()) {
            println!("{label}: {d:?}");
        }
    }
}
