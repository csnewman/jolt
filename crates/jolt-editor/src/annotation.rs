// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/EditorGutterComponentImpl.java (calcAnnotationsSize, paintAnnotations)
// - platform/editor-ui-api/src/com/intellij/openapi/editor/TextAnnotationGutterProvider.java

//! Text annotations in the gutter (`TextAnnotationGutterProvider`s), such as a VCS annotation's
//! dates and authors: columns of text per line at the gutter's left, each line in its color over
//! its background.

use gpui::{App, Hsla, SharedString};

use crate::gutter::Annotations;

/// `GAP_BETWEEN_ANNOTATIONS`: what a column using a margin adds after its widest text.
const GAP_BETWEEN_ANNOTATIONS: f32 = 5.;

/// The annotations an editor shows: their columns, and for each line its text color and
/// background, which all columns share.
#[derive(Clone, Debug, Default)]
pub struct GutterAnnotation {
    pub columns: Vec<AnnotationColumn>,
    pub foreground: Vec<Hsla>,
    pub background: Vec<Option<Hsla>>,
}

/// A column (`TextAnnotationGutterProvider`): its text for each line, painted from its left edge
/// (the New UI's left margin is 0), and whether it ends in the gap between annotations
/// (`useMargin`). A filler (`TextAnnotationGutterProvider.Filler`) has no text, only its width.
#[derive(Clone, Debug, Default)]
pub struct AnnotationColumn {
    pub lines: Vec<SharedString>,
    pub filler: Option<f32>,
    pub margin: bool,
}

impl GutterAnnotation {
    /// The columns' widths (`calcAnnotationsSize`): the widest text in the UI font (the New UI's
    /// `JBFont.regular()`) with the gap when the column uses a margin, or a filler's width; a
    /// column without text takes no room.
    pub(crate) fn widths(&self, cx: &App) -> Vec<f32> {
        let theme = jolt_ui::ActiveTheme::theme(cx);
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let text_system = cx.text_system();
        let id = text_system.resolve_font(&font);
        // `stringWidth` of the font `getFontWithFallbackIfNeeded` gives, whose metrics are
        // fractional: the advances' sum, truncated.
        let width = |text: &str| -> f32 {
            text.chars().map(|ch| text_system.advance(id, size, ch).map_or(0., |advance| f32::from(advance.width))).sum::<f32>().floor()
        };
        self.columns
            .iter()
            .map(|column| {
                let widest = column.lines.iter().map(|text| width(text)).fold(0., f32::max);
                let content = if widest > 0. { widest } else { column.filler.unwrap_or(0.) };
                if content > 0. && column.margin { content + GAP_BETWEEN_ANNOTATIONS } else { content }
            })
            .collect()
    }

    /// Follows an edit that replaced lines `first..=last` with `first` and `inserted` more: the
    /// edited lines lose their annotation, as `UpToDateLineNumberProvider` maps changed lines to
    /// none, and the lines after them move with the text.
    pub(crate) fn edit(&mut self, first: usize, last: usize, inserted: usize) {
        fn splice<T: Clone>(lines: &mut Vec<T>, first: usize, last: usize, inserted: usize, empty: T) {
            if first >= lines.len() {
                return;
            }
            let end = (last + 1).min(lines.len());
            lines.splice(first..end, std::iter::repeat_n(empty, inserted + 1));
        }
        for column in &mut self.columns {
            if !column.lines.is_empty() {
                splice(&mut column.lines, first, last, inserted, SharedString::default());
            }
        }
        let normal = self.foreground.first().copied().unwrap_or_default();
        splice(&mut self.foreground, first, last, inserted, normal);
        splice(&mut self.background, first, last, inserted, None);
    }

    /// The area the gutter keeps for the columns: their total width, and the gap after them when
    /// the last column with any width uses a margin (`myGapAfterAnnotations`).
    pub(crate) fn area(&self, widths: &[f32]) -> Annotations {
        let gap = self.columns.iter().zip(widths).rev().find(|(_, width)| **width > 0.).is_some_and(|(column, _)| column.margin);
        Annotations { width: widths.iter().sum(), gap }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_clear_the_changed_lines_and_move_the_rest() {
        let text = |lines: &[&str]| lines.iter().map(|line| SharedString::from(line.to_string())).collect::<Vec<_>>();
        let mut annotation = GutterAnnotation {
            columns: vec![AnnotationColumn { lines: text(&["a", "b", "c", "d"]), filler: None, margin: true }],
            foreground: vec![Hsla::default(); 4],
            background: vec![None; 4],
        };
        // A new line typed at the end of line 1: line 1 and the new line are changed.
        annotation.edit(1, 1, 1);
        assert_eq!(annotation.columns[0].lines, text(&["a", "", "", "c", "d"]));
        // Lines 2 to 3 joined: one changed line left.
        annotation.edit(2, 3, 0);
        assert_eq!(annotation.columns[0].lines, text(&["a", "", "", "d"]));
        assert_eq!(annotation.foreground.len(), 4);
    }
}
