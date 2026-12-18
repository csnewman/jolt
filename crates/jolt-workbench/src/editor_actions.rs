// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ide/actions/SearchWebAction.java
// - platform/util/src/com/intellij/util/io/URLUtil.java
// - platform/platform-impl/src/com/intellij/ide/util/GotoLineNumberDialog.java
// - platform/lang-impl/src/com/intellij/ide/scratch/ScratchFileCreator.java

use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// URLUtil.encodeURIComponent operates on UTF-8 bytes and uses %20 for spaces.
pub(super) fn web_search_url(query: &str) -> String {
    use std::fmt::Write;
    let mut url = String::from("https://www.google.com/search?q=");
    for b in query.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            url.push(b as char);
        } else {
            write!(&mut url, "%{b:02X}").unwrap();
        }
    }
    url
}

pub(super) fn create_scratch(source: &Path, text: &str) -> io::Result<PathBuf> {
    let config = jolt_settings::config_dir().ok_or_else(|| io::Error::other("No configuration directory"))?;
    let ext = source.extension().and_then(|s| s.to_str()).filter(|s| !s.is_empty()).unwrap_or("txt");
    write_scratch(&config.join("scratches"), ext, text)
}

/// ScratchFileCreator.getNextAvailableName reserves the stem across extensions.
/// Use exclusive creation so concurrent windows never overwrite each other's files.
fn write_scratch(dir: &Path, extension: &str, text: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let used: std::collections::HashSet<_> =
        std::fs::read_dir(dir)?.flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_lowercase())).collect();
    for n in 0usize.. {
        let name = if n == 0 { "scratch".to_owned() } else { format!("scratch_{n}") };
        if used.contains(&name) {
            continue;
        }
        let path = dir.join(format!("{name}.{extension}"));
        match std::fs::File::create_new(&path) {
            Ok(mut f) => {
                f.write_all(text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// GotoLineNumberDialog.getCoordinates accepts line, line:column and :column.
pub(super) fn coordinates(s: &str, current: usize) -> Option<(usize, usize)> {
    let re = regex::Regex::new(r"^\s*(\d+)?\s*(?:[,:]?\s*(\d+)?)?\s*$").unwrap();
    let m = re.captures(s)?;
    let line = match m.get(1) {
        Some(n) => n.as_str().parse::<usize>().ok()?.checked_sub(1)?,
        None => current,
    };
    let column = match m.get(2) {
        Some(n) => n.as_str().parse::<usize>().ok()?.saturating_sub(1),
        None => 0,
    };
    Some((line, column))
}

#[test]
fn go_to_coordinates() {
    assert_eq!(coordinates("4:6", 0), Some((3, 5)));
    assert_eq!(coordinates(":2", 5), Some((5, 1)));
    assert_eq!(coordinates("0", 0), None);
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_is_one_parameter() {
        assert_eq!(web_search_url("a &b=+#\nβ!()~"), "https://www.google.com/search?q=a%20%26b%3D%2B%23%0A%CE%B2!()~");
    }

    #[test]
    fn scratch_preserves_selection_and_uses_an_unused_stem() {
        let dir = std::env::temp_dir().join(format!("jolt-scratch-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let first = write_scratch(&dir, "txt", "é\r\n😀").unwrap();
        let next = write_scratch(&dir, "rs", "second").unwrap();
        assert_eq!(next, dir.join("scratch_1.rs"));
        assert_eq!(std::fs::read_to_string(first).unwrap(), "é\r\n😀");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
