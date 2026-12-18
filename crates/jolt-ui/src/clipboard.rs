// Copyright 2000-2023 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ide/CopyPasteManagerWithHistory.java
// - platform/platform-impl/src/com/intellij/openapi/editor/actions/PasteFromHistoryAction.java

//! Text copied in this application, shared across project windows and never persisted.
use gpui::{App, ClipboardItem, Global, SharedString};

#[derive(Default)]
struct History(Vec<SharedString>);
impl Global for History {}

impl History {
    fn remember(&mut self, text: &str) {
        // registry.properties: clipboard.history.max.items and clipboard.history.max.memory
        if text.is_empty() || text.len() > 10_000_000 {
            return;
        }
        self.0.retain(|s| s.as_ref() != text);
        self.0.insert(0, text.to_owned().into());
        let mut bytes = 0;
        let n = self
            .0
            .iter()
            .take(100)
            .take_while(|s| {
                bytes += s.len();
                bytes <= 10_000_000
            })
            .count();
        self.0.truncate(n);
    }
}

pub fn write(text: String, cx: &mut App) {
    cx.default_global::<History>().remember(&text);
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

pub fn entries(cx: &mut App) -> Vec<SharedString> {
    if let Some(value) = cx.read_from_clipboard().and_then(|i| i.text()) {
        cx.default_global::<History>().remember(&value);
    }
    cx.default_global::<History>().0.clone()
}

#[test]
fn history_deduplicates_and_bounds_entries() {
    let mut h = History::default();
    for i in 0..120 {
        h.remember(&i.to_string())
    }
    h.remember("23");
    assert_eq!(h.0.len(), 100);
    assert_eq!(h.0[0], "23");
    assert_eq!(h.0[1], "119");
}
