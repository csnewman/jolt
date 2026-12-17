// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/util-rt/src/com/intellij/openapi/util/io/FileUtilRt.java (file size limits).

//! Documents: file text in a rope, so editing and line lookup stay cheap however large the file.

use std::path::Path;
use std::sync::Arc;

use ropey::Rope;

/// Above this size language features are off and the file is not sent to language servers
/// (`FileUtilRt.DEFAULT_INTELLISENSE_LIMIT`).
pub const INTELLISENSE_LIMIT: u64 = 2500 * 1024;

/// Above this size the file is not loaded as a document (`FileUtilRt.LARGE_FOR_CONTENT_LOADING`).
/// Such files will open in a read-only, paged viewer.
pub const CONTENT_LOAD_LIMIT: u64 = 20 * 1024 * 1024;

#[derive(Clone)]
pub struct Document {
    rope: Rope,
    /// Whether the file is small enough for language features.
    pub language_features: bool,
}

impl Document {
    pub fn from_text(text: &str) -> Self {
        let size = text.len() as u64;
        Self { rope: Rope::from_str(text), language_features: size <= INTELLISENSE_LIMIT }
    }

    pub fn line_count(&self) -> usize {
        // A final line break starts an empty last line, which IntelliJ numbers too.
        self.rope.len_lines()
    }

    /// The number of characters in line `index`, without its line break.
    pub fn line_len(&self, index: usize) -> usize {
        let line = self.rope.line(index);
        let mut len = line.len_chars();
        while len > 0 && matches!(line.char(len - 1), '\n' | '\r') {
            len -= 1;
        }
        len
    }

    /// Characters `start..end` of line `index` (clamped to the line, without its line break).
    pub fn line_slice(&self, index: usize, start: usize, end: usize) -> String {
        let len = self.line_len(index);
        let end = end.min(len);
        let start = start.min(end);
        self.rope.line(index).slice(start..end).chars().collect()
    }

    /// The character index of `column` in `line`.
    pub fn char_index(&self, line: usize, column: usize) -> usize {
        self.rope.line_to_char(line) + column.min(self.line_len(line))
    }

    /// The text between two character indexes.
    pub fn text(&self, start: usize, end: usize) -> String {
        let end = end.min(self.rope.len_chars());
        self.rope.slice(start.min(end)..end).chars().collect()
    }

    /// The character at `column` of `line`, if it is not past the end.
    pub fn char_at(&self, line: usize, column: usize) -> Option<char> {
        (column < self.line_len(line)).then(|| self.rope.line(line).char(column))
    }

    /// The whole text.
    pub fn contents(&self) -> String {
        self.rope.to_string()
    }

    /// The character index of a byte offset.
    pub fn byte_to_char(&self, byte: usize) -> usize {
        self.rope.byte_to_char(byte.min(self.rope.len_bytes()))
    }

    /// The number of characters.
    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    /// The (line, column) of a character index.
    pub fn position_of(&self, char_index: usize) -> (usize, usize) {
        let char_index = char_index.min(self.rope.len_chars());
        let line = self.rope.char_to_line(char_index);
        (line, char_index - self.rope.line_to_char(line))
    }

    /// The UTF-16 offset of a character index, for text input.
    pub fn char_to_utf16(&self, char_index: usize) -> usize {
        self.rope.char_to_utf16_cu(char_index.min(self.rope.len_chars()))
    }

    /// The character index of a UTF-16 offset.
    pub fn utf16_to_char(&self, utf16: usize) -> usize {
        self.rope.utf16_cu_to_char(utf16.min(self.rope.len_utf16_cu()))
    }

    /// Replaces the characters `start..end` with `text`.
    pub fn replace(&mut self, start: usize, end: usize, text: &str) {
        let len = self.rope.len_chars();
        let (start, end) = (start.min(len), end.min(len));
        let (start, end) = (start.min(end), start.max(end));
        if start < end {
            self.rope.remove(start..end);
        }
        if !text.is_empty() {
            self.rope.insert(start, text);
        }
    }

    /// The text of line `index` without its line break.
    pub fn line(&self, index: usize) -> String {
        self.line_slice(index, 0, usize::MAX)
    }
}

/// What opening a file produced.
#[derive(Clone)]
pub enum Opened {
    Text(Arc<Document>),
    /// Larger than [`CONTENT_LOAD_LIMIT`]: shown by the large-file viewer, not yet ported.
    TooLarge {
        size: u64,
    },
    /// Not valid UTF-8.
    Binary,
    Error(String),
}

pub fn open(path: &Path) -> Opened {
    let size = match std::fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(error) => return Opened::Error(error.to_string()),
    };
    if size > CONTENT_LOAD_LIMIT {
        return Opened::TooLarge { size };
    }
    match std::fs::read(path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Opened::Text(Arc::new(Document::from_text(&text))),
            Err(_) => Opened::Binary,
        },
        Err(error) => Opened::Error(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_without_breaks() {
        let document = Document::from_text("a\r\nbb\n\nc");
        assert_eq!(document.line_count(), 4);
        assert_eq!(document.line(0), "a");
        assert_eq!(document.line(1), "bb");
        assert_eq!(document.line(2), "");
        assert_eq!(document.line(3), "c");
    }

    #[test]
    fn replace_and_positions() {
        let mut document = Document::from_text("ab\ncd");
        document.replace(1, 4, "X");
        assert_eq!(document.line(0), "aXd");
        assert_eq!(document.position_of(2), (0, 2));
        let mut document = Document::from_text("é\n😀x");
        assert_eq!(document.char_to_utf16(3), 4);
        assert_eq!(document.char_to_utf16(4), 5);
        assert_eq!(document.utf16_to_char(5), 4);
        document.replace(2, 2, "\n");
        assert_eq!(document.line_count(), 3);
    }

    #[test]
    fn final_line_break_starts_an_empty_line() {
        assert_eq!(Document::from_text("a\n").line_count(), 2);
    }
}
