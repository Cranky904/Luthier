//! In-document find & replace.

use crate::text::TextModel;
use regex::{Regex, RegexBuilder};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchQuery {
    pub pattern: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

impl SearchQuery {
    pub fn compile(&self) -> Result<Regex, String> {
        let mut pattern = if self.regex {
            self.pattern.clone()
        } else {
            regex::escape(&self.pattern)
        };
        if self.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .multi_line(true)
            .build()
            .map_err(|e| match e {
                regex::Error::Syntax(s) => s.lines().last().unwrap_or("invalid pattern").to_owned(),
                other => other.to_string(),
            })
    }
}

pub(crate) struct Search {
    pub query: SearchQuery,
    re: Regex,
    /// Match ranges in char indices, in order.
    pub matches: Vec<Range<usize>>,
    pub current: Option<usize>,
    revision: Option<u64>,
}

impl Search {
    pub fn new(query: SearchQuery) -> Result<Self, String> {
        let re = query.compile()?;
        Ok(Self { query, re, matches: Vec::new(), current: None, revision: None })
    }

    /// Recomputes matches if the text changed since last time.
    pub fn refresh(&mut self, text: &TextModel) {
        if self.revision == Some(text.revision()) {
            return;
        }
        self.revision = Some(text.revision());
        self.matches.clear();
        if self.query.pattern.is_empty() {
            self.current = None;
            return;
        }
        let haystack = text.rope().to_string();
        // Walk byte offsets forward once to convert them to char offsets.
        let mut byte = 0;
        let mut chars = 0;
        let mut to_char = |target: usize| {
            chars += haystack[byte..target].chars().count();
            byte = target;
            chars
        };
        for m in self.re.find_iter(&haystack) {
            if m.is_empty() {
                continue;
            }
            let start = to_char(m.start());
            let end = to_char(m.end());
            self.matches.push(start..end);
        }
        if let Some(c) = self.current
            && c >= self.matches.len()
        {
            self.current = None;
        }
    }

    /// The replacement text for one match (expanding `$1` etc. in regex mode).
    pub fn replacement_for(&self, text: &TextModel, m: &Range<usize>, replacement: &str) -> String {
        if !self.query.regex {
            return replacement.to_owned();
        }
        let found = text.slice(m.clone());
        match self.re.captures(&found) {
            Some(caps) => {
                let mut out = String::new();
                caps.expand(replacement, &mut out);
                out
            }
            None => replacement.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_in_char_offsets() {
        let t = TextModel::new("Ébène Ana — ana\nANA");
        let mut s = Search::new(SearchQuery { pattern: "ana".into(), ..Default::default() }).unwrap();
        s.refresh(&t);
        assert_eq!(s.matches, [6..9, 12..15, 16..19]);

        let mut s = Search::new(SearchQuery {
            pattern: "Ana".into(),
            case_sensitive: true,
            whole_word: true,
            ..Default::default()
        })
        .unwrap();
        s.refresh(&t);
        assert_eq!(s.matches, [6..9]);
    }

    #[test]
    fn regex_replacement_expands_groups() {
        let t = TextModel::new("Mr Smith");
        let mut s = Search::new(SearchQuery {
            pattern: r"Mr (\w+)".into(),
            regex: true,
            ..Default::default()
        })
        .unwrap();
        s.refresh(&t);
        assert_eq!(s.replacement_for(&t, &s.matches[0].clone(), "Sir $1"), "Sir Smith");
        assert!(SearchQuery { pattern: "(".into(), regex: true, ..Default::default() }.compile().is_err());
    }
}
