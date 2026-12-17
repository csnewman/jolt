// Copyright 2000-2023 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from plugins/git4idea/backend/src/validators/GitRefNameValidator.java.

//! Branch and tag names as git accepts them (`GitRefNameValidator`): what typing cleans up, and
//! what makes a name invalid. The patterns use look-arounds, so they are scanned here in the order
//! their alternatives match, against the original text as `replaceAll` matches them.

/// `git.branch.cleanup.symbol`'s default: what spaces and control characters become.
pub const CLEANUP_SYMBOL: &str = "-";

/// `DROP`'s invalid characters: `~:^?*"[\`.
const INVALID: &[char] = &['~', ':', '^', '?', '*', '"', '[', '\\'];

/// `cleanUpBranchNameOnTyping`: drops what can't be in a name (a leading `.`, `-` or `/`, the
/// invalid characters, `@{`, a slash before a slash, a dot before a dot or a slash or after a
/// slash), then replaces runs of spaces and each control character with the symbol.
pub fn clean_up_on_typing(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut kept = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let previous = i.checked_sub(1).map(|j| chars[j]);
        if i == 0 && matches!(c, '.' | '-' | '/') || INVALID.contains(&c) {
            i += 1;
        } else if c == '@' && next == Some('{') {
            i += 2;
        } else if c == '/' && next == Some('/') || c == '.' && (next == Some('.') || next == Some('/')) || c == '.' && previous == Some('/')
        {
            i += 1;
        } else {
            kept.push(c);
            i += 1;
        }
    }
    // `REPLACE`: " +" and each control character (0-31, DEL).
    let mut text = String::with_capacity(kept.len());
    let mut in_spaces = false;
    for c in kept {
        if c == ' ' {
            if !in_spaces {
                text.push_str(CLEANUP_SYMBOL);
            }
            in_spaces = true;
            continue;
        }
        in_spaces = false;
        if (c as u32) < 32 || c == '\u{7F}' {
            text.push_str(CLEANUP_SYMBOL);
        } else {
            text.push(c);
        }
    }
    text
}

/// `cleanUpBranchName`: the typing clean-up, then a trailing `.`, `/` or `.lock` dropped
/// (`ENDPATTERNS`).
pub fn clean_up(name: &str) -> String {
    let mut text = clean_up_on_typing(name);
    if let Some(stripped) = text.strip_suffix(".lock") {
        text = stripped.to_owned();
    } else if text.ends_with(['.', '/']) {
        text.pop();
    }
    text
}

/// `checkInput`: a name with something in it that no pattern matches, which is a name the
/// clean-up leaves as it is.
pub fn is_valid(name: &str) -> bool {
    !name.trim().is_empty() && clean_up(name) == name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_up_names_as_typed() {
        assert_eq!(clean_up_on_typing("my new  branch"), "my-new-branch");
        assert_eq!(clean_up_on_typing("-feature"), "feature");
        assert_eq!(clean_up_on_typing("a..b"), "a.b");
        assert_eq!(clean_up_on_typing("a//b"), "a/b");
        assert_eq!(clean_up_on_typing("a/.b"), "a/b");
        assert_eq!(clean_up_on_typing("a@{b~c"), "abc");
        // Only the very first character is checked for a leading dot.
        assert_eq!(clean_up_on_typing("..a"), ".a");
    }

    #[test]
    fn validates_names() {
        assert!(is_valid("feature/x"));
        assert!(!is_valid("feature."));
        assert!(!is_valid("x.lock"));
        assert!(!is_valid("a b"));
        assert!(!is_valid(" "));
        assert_eq!(clean_up("x.lock"), "x");
    }
}
