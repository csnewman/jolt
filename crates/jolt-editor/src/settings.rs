// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/ide-core-impl/src/com/intellij/openapi/editor/ex/EditorSettingsExternalizable.java (the options and their defaults).

//! The editor options of Editor | General | Appearance that the editor follows.

use gpui::{App, Global};

/// `EditorSettingsExternalizable.BLINKING_RANGE`.
pub const BLINK_PERIOD_RANGE: (u64, u64) = (100, 2000);

#[derive(Clone, Debug, PartialEq)]
pub struct EditorSettings {
    /// `IS_CARET_BLINKING` and `CARET_BLINKING_PERIOD`.
    pub blink_caret: bool,
    pub blink_period_ms: u64,
    /// `ARE_LINE_NUMBERS_SHOWN`.
    pub line_numbers: bool,
    pub numeration: usize,
    pub indent_guides: bool,
    pub sticky_lines: bool,
    pub whitespaces: bool,
    pub space_regions: [bool; 4],
    pub block_caret: bool,
    pub full_height: bool,
    /// `IS_RIGHT_MARGIN_SHOWN` (Show hard wrap and visual guides).
    pub right_margin: bool,
    /// Rounded corners for selection and highlighting (`roundedHighlightingOption`, on with
    /// Islands).
    pub rounded_highlighting: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            blink_caret: true,
            blink_period_ms: 500,
            line_numbers: true,
            numeration: 0,
            indent_guides: true,
            sticky_lines: false,
            whitespaces: false,
            space_regions: [true; 4],
            block_caret: false,
            full_height: false,
            right_margin: true,
            rounded_highlighting: true,
        }
    }
}

impl Global for EditorSettings {}

impl EditorSettings {
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_default()
    }
}
