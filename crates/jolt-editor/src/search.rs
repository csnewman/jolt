// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/lang-impl/src/com/intellij/find/impl/livePreview/LivePreviewController.java (MATCHES_LIMIT)
// - platform/lang-impl/src/com/intellij/find/FindModel.java (the options)

//! Searching a document as the editor's find bar does: plain text or a regular expression, with or
//! without case, optionally whole words only.

use regex::{Regex, RegexBuilder};

use crate::document::Document;

/// `LivePreviewController.MATCHES_LIMIT`: the most matches a live search looks for.
pub const MATCHES_LIMIT: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub regex: bool,
}

/// A compiled search.
pub struct Search {
    regex: Regex,
    options: SearchOptions,
}

impl Search {
    /// `None` for an empty query; an error for an invalid regular expression.
    pub fn new(query: &str, options: SearchOptions) -> Option<Result<Self, String>> {
        if query.is_empty() {
            return None;
        }
        let pattern = if options.regex { query.to_owned() } else { regex::escape(query) };
        let pattern = if options.whole_words { format!(r"\b(?:{pattern})\b") } else { pattern };
        Some(
            RegexBuilder::new(&pattern)
                .case_insensitive(!options.case_sensitive)
                .multi_line(true)
                .build()
                .map(|regex| Self { regex, options })
                .map_err(|error| error.to_string()),
        )
    }

    /// The matches as character ranges, at most `limit`.
    pub fn find_all(&self, document: &Document, limit: usize) -> Vec<(usize, usize)> {
        let text = document.contents();
        self.regex
            .find_iter(&text)
            .filter(|m| !m.is_empty())
            .take(limit)
            .map(|m| (document.byte_to_char(m.start()), document.byte_to_char(m.end())))
            .collect()
    }

    /// The replacement for the match at `start..end` (characters): the replace text, with `$1`
    /// style groups expanded for a regular expression.
    pub fn replacement(&self, document: &Document, start: usize, end: usize, replace: &str) -> String {
        if !self.options.regex {
            return replace.to_owned();
        }
        let matched = document.text(start, end);
        match self.regex.captures(&matched) {
            Some(captures) => {
                let mut out = String::new();
                captures.expand(replace, &mut out);
                out
            }
            None => replace.to_owned(),
        }
    }
}

/// The occurrence to show first: the first match at or after `from` (a character index),
/// wrapping to the first.
pub fn first_from(matches: &[(usize, usize)], from: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(matches.iter().position(|(start, _)| *start >= from).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(text: &str, query: &str, options: SearchOptions) -> Vec<(usize, usize)> {
        let document = Document::from_text(text);
        Search::new(query, options).unwrap().unwrap().find_all(&document, MATCHES_LIMIT)
    }

    #[test]
    fn plain_text_ignores_case_by_default() {
        assert_eq!(find("Jolt jolt JOLT", "jolt", SearchOptions::default()), vec![(0, 4), (5, 9), (10, 14)]);
        let case = SearchOptions { case_sensitive: true, ..Default::default() };
        assert_eq!(find("Jolt jolt JOLT", "jolt", case), vec![(5, 9)]);
    }

    #[test]
    fn whole_words_and_regex() {
        let words = SearchOptions { whole_words: true, ..Default::default() };
        assert_eq!(find("cat concat cat.", "cat", words), vec![(0, 3), (11, 14)]);
        let regex = SearchOptions { regex: true, ..Default::default() };
        assert_eq!(find("a1 b22 c333", r"\d+", regex), vec![(1, 2), (4, 6), (8, 11)]);
        assert!(Search::new("(", regex).unwrap().is_err());
    }

    #[test]
    fn ranges_are_characters() {
        assert_eq!(find("é😀x é", "é", SearchOptions::default()), vec![(0, 1), (4, 5)]);
    }

    #[test]
    fn regex_replacement_expands_groups() {
        let document = Document::from_text("key = value");
        let search = Search::new(r"(\w+) = (\w+)", SearchOptions { regex: true, ..Default::default() }).unwrap().unwrap();
        assert_eq!(search.replacement(&document, 0, 11, "$2 = $1"), "value = key");
    }

    #[test]
    fn first_occurrence_after_the_caret_wraps() {
        let matches = [(0, 1), (5, 6), (9, 10)];
        assert_eq!(first_from(&matches, 4), Some(1));
        assert_eq!(first_from(&matches, 10), Some(0));
    }
}
