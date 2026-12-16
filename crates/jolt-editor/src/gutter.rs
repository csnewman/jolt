// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/EditorGutterLayout.java (createNewUILayout)
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/EditorGutterComponentImpl.java (area widths, separator)
// - platform/util/ui/src/com/intellij/util/ui/JBUI.java (CurrentTheme.Editor.Gutter)

//! The New UI gutter of a text editor: which areas it has, how wide each is, and where the line
//! numbers and the separator line go.

/// `JBUI.CurrentTheme.Editor.Gutter.emptyAnnotationAreaWidth`.
const EMPTY_ANNOTATION_AREA_WIDTH: f32 = 4.;
/// `gapAfterVcsMarkersWidth`, used before the line numbers.
const GAP_BEFORE_LINE_NUMBERS: f32 = 4.;
/// `GAP_AFTER_LINE_NUMBERS_WIDTH`.
const GAP_AFTER_LINE_NUMBERS: f32 = 4.;
/// `EditorGutterLayout.getInitialGutterWidth()` (`START_ICON_AREA_WIDTH`), which text editors set as
/// the initial icon area width.
const ICONS_AREA_WIDTH: f32 = 17.;
/// `GAP_AFTER_ICONS_WIDTH`.
const GAP_AFTER_ICONS: f32 = 4.;
/// `AllIcons.Gutter.Fold` is 9x9; the folding area adds 2 while the folding outline is shown.
const FOLDING_AREA_WIDTH: f32 = 9. + 2.;
/// `FREE_PAINTERS_EXTRA_RIGHT_AREA_WIDTH`, then a 1px gap.
const EXTRA_RIGHT_FREE_PAINTERS: f32 = 8.;
const LAST_GAP: f32 = 1.;
/// The width of `AllIcons.Debugger.Db_set_breakpoint`, the least line number area width
/// (`getInitialLineNumberWidth`, a placeholder for breakpoints).
const BREAKPOINT_ICON_WIDTH: f32 = 12.;
/// The separator is drawn this far inside the gutter's right edge (`getWhitespaceSeparatorOffset`).
const SEPARATOR_INSET: f32 = 3.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GutterLayout {
    /// Where the line number area starts.
    pub line_numbers_x: f32,
    pub line_numbers_width: f32,
    pub width: f32,
    pub separator_x: f32,
}

impl GutterLayout {
    /// The layout of a text editor gutter with line numbers, line markers and the folding outline
    /// shown (the defaults), no annotations, and the free painter areas hidden until something
    /// paints there. `max_line_number_width` is the width of the largest line number in the line
    /// number font (`calcLineNumbersAreaWidth`).
    pub fn new(max_line_number_width: f32) -> Self {
        let line_numbers_x = EMPTY_ANNOTATION_AREA_WIDTH + GAP_BEFORE_LINE_NUMBERS;
        let line_numbers_width = BREAKPOINT_ICON_WIDTH.max(max_line_number_width);
        let width = line_numbers_x
            + line_numbers_width
            + GAP_AFTER_LINE_NUMBERS
            + ICONS_AREA_WIDTH
            + GAP_AFTER_ICONS
            + FOLDING_AREA_WIDTH
            + EXTRA_RIGHT_FREE_PAINTERS
            + LAST_GAP;
        Self { line_numbers_x, line_numbers_width, width, separator_x: width - SEPARATOR_INSET }
    }
}

impl GutterLayout {
    /// The layout without line numbers (`isLineNumbersShown` off): the gap before them, their
    /// area and the gap after them are left out.
    /// No gutter, as an editor embedded in a component has (`EditorTextField`).
    pub fn none() -> Self {
        Self { line_numbers_x: 0., line_numbers_width: 0., width: 0., separator_x: 0. }
    }

    pub fn without_line_numbers() -> Self {
        let width = EMPTY_ANNOTATION_AREA_WIDTH
            + ICONS_AREA_WIDTH
            + GAP_AFTER_ICONS
            + FOLDING_AREA_WIDTH
            + EXTRA_RIGHT_FREE_PAINTERS
            + LAST_GAP;
        Self { line_numbers_x: EMPTY_ANNOTATION_AREA_WIDTH, line_numbers_width: 0., width, separator_x: width - SEPARATOR_INSET }
    }
}

/// Java's `FontMetrics.stringWidth` rounds the advance sum.
pub fn string_width(advance_sum: f32) -> f32 {
    (advance_sum + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_digit_file_matches_intellij() {
        // "27" in JetBrains Mono 12: 2 x 7.2 = 14.4, rounded to 14. IntelliJ's gutter is 67px with
        // the separator at 64.
        let layout = GutterLayout::new(string_width(14.4));
        assert_eq!(layout.width, 67.);
        assert_eq!(layout.separator_x, 64.);
        assert_eq!(layout.line_numbers_x + layout.line_numbers_width, 22.);
    }
}
