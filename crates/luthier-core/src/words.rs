//! Word counting. Uses Unicode word boundaries, so punctuation and Markdown
//! markers (`#`, `*`, `>`) never count as words, and contractions count once.

use unicode_segmentation::UnicodeSegmentation;

pub fn count(text: &str) -> usize {
    text.unicode_words().count()
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_prose() {
        assert_eq!(super::count("# Chapter One\n\n*She* didn't look back — ever."), 7);
        assert_eq!(super::count(""), 0);
    }
}
