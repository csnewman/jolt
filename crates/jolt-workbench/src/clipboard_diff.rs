// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/diff-impl/src/com/intellij/diff/actions/CompareClipboardWithSelectionAction.java
// - platform/diff-impl/src/com/intellij/diff/tools/simple/SimpleDiffViewer.java
// - platform/diff-impl/src/com/intellij/diff/tools/simple/SimpleDiffViewerHighlighters.kt

//! A snapshot comparison. Aligned rows give the two sides a shared scroll position.
use gpui::{Context, SharedString, Window, div, prelude::*, px};
use jolt_ui::{
    ActionButton, ActiveTheme,
    action_toolbar::ActionToolbar,
    uniform_list::{ScrollStrategy, UniformListScrollHandle, uniform_list},
};
use similar::{DiffTag, TextDiff};
use std::sync::Arc;

struct Row {
    sides: [Option<usize>; 2],
    kind: DiffTag,
}

struct Comparison {
    text: [String; 2],
    offsets: [Vec<usize>; 2],
    rows: Vec<Row>,
    changes: Vec<usize>,
}

impl Comparison {
    fn new(left: String, right: String) -> Self {
        let text = [left, right].map(|s| s.replace("\r\n", "\n").replace('\r', "\n"));
        let offsets = text.each_ref().map(|s| std::iter::once(0).chain(s.match_indices('\n').map(|(i, _)| i + 1)).collect());
        let mut rows = Vec::new();
        let mut changes = Vec::new();
        let diff = TextDiff::configure().timeout(std::time::Duration::from_secs(1)).diff_lines(&text[0], &text[1]);
        for op in diff.ops() {
            let kind = op.tag();
            if kind != DiffTag::Equal {
                changes.push(rows.len())
            }
            let ranges = [op.old_range(), op.new_range()];
            for i in 0..ranges[0].len().max(ranges[1].len()) {
                rows.push(Row { sides: ranges.each_ref().map(|range| (i < range.len()).then_some(range.start + i)), kind });
            }
        }
        Self { text, offsets, rows, changes }
    }
    fn line(&self, side: usize, i: usize) -> &str {
        let offsets = &self.offsets[side];
        let end = offsets.get(i + 1).copied().unwrap_or(self.text[side].len());
        &self.text[side][offsets[i]..end]
    }
}

pub(super) struct ClipboardDiff {
    pub title: SharedString,
    right: String,
    data: Option<Arc<Comparison>>,
    selected: usize,
    scroll: UniformListScrollHandle,
}

impl ClipboardDiff {
    pub fn new(name: &str, path: &std::path::Path, editor: &gpui::Entity<jolt_editor::Editor>, cx: &mut Context<Self>) -> Self {
        let left = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let editor = editor.read(cx);
        let selection = editor.selected_text();
        let first = editor.selection().map_or(0, |(start, _)| start.line);
        let line = editor.caret().line.saturating_sub(first);
        let prefix = if selection.is_some() { "Selection from " } else { "" };
        let right = selection.unwrap_or_else(|| editor.text());
        let task = cx.background_spawn(async move { Comparison::new(left, right) });
        cx.spawn(async move |this, cx| {
            let data = task.await;
            this.update(cx, |this, cx| {
                let index = data.rows.iter().position(|r| r.sides[1] == Some(line)).unwrap_or_default();
                this.selected = data.changes.partition_point(|&row| row < index).min(data.changes.len().saturating_sub(1));
                this.scroll.scroll_to_item(index, ScrollStrategy::Center);
                this.data = Some(Arc::new(data));
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            title: format!("Clipboard vs {name}").into(),
            right: format!("{prefix}{name} ({})", path.parent().unwrap_or(path).display()),
            data: None,
            selected: 0,
            scroll: Default::default(),
        }
    }

    fn step(&mut self, next: bool, cx: &mut Context<Self>) {
        let Some(data) = &self.data else { return };
        if data.changes.is_empty() {
            return;
        }
        let n = data.changes.len();
        self.selected = (self.selected + if next { 1 } else { n - 1 }) % n;
        self.scroll.scroll_to_item(data.changes[self.selected], ScrollStrategy::Center);
        cx.notify();
    }
}

impl Render for ClipboardDiff {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let background = jolt_ui::current_theme::editor::background(theme);
        let fg = jolt_ui::current_theme::editor::foreground(theme);
        let divider = theme.color_or("Separator.separatorColor", 0x33353B);
        let status = match self.data.as_ref().map(|d| d.changes.len()) {
            None => "Computing differences…".to_string(),
            Some(0) => "Contents are identical".to_string(),
            Some(1) => "1 difference".to_string(),
            Some(n) => format!("{n} differences"),
        };
        let disabled = self.data.as_ref().is_none_or(|d| d.changes.is_empty());
        let toolbar = ActionToolbar::new("diff-nav")
            .button(
                ActionButton::new("previous", "expui/general/up.svg")
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .button(
                ActionButton::new("next", "expui/general/down.svg")
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            );
        let rows = self.data.clone().map(|data| {
            uniform_list("diff-rows", data.rows.len(), move |range, _, cx| {
                let t = cx.theme();
                let metrics = jolt_editor::metrics::EditorMetrics::new(
                    &t.editor_font_family,
                    t.editor_font_size,
                    t.editor_line_spacing.unwrap_or(jolt_editor::metrics::DEFAULT_LINE_SPACING),
                    cx,
                );
                let muted = t.scheme_color("LINE_NUMBERS_COLOR").unwrap_or(fg);
                let digits = data.offsets.iter().map(|o| o.len().to_string().len()).max().unwrap_or(1);
                let gutter = px((digits + 2) as f32 * metrics.space_width);
                range
                    .map(|idx| {
                        let row = &data.rows[idx];
                        let key = match row.kind {
                            DiffTag::Insert => "DIFF_INSERTED",
                            DiffTag::Delete => "DIFF_DELETED",
                            DiffTag::Replace => "DIFF_MODIFIED",
                            DiffTag::Equal => "",
                        };
                        let color = t.scheme_attributes(key).and_then(|a| a.background).map(jolt_ui::hsla).unwrap_or(background);
                        div()
                            .flex()
                            .w_full()
                            .h(metrics.line_height_px())
                            .line_height(metrics.line_height_px())
                            .font(gpui::font(t.editor_font_family.clone()))
                            .text_size(t.editor_font_size)
                            .text_color(fg)
                            .children(row.sides.into_iter().enumerate().map(|(side, line)| {
                                let number = line.map(|i| format!("{:>digits$}", i + 1)).unwrap_or_default();
                                let value =
                                    line.map(|i| data.line(side, i).trim_end_matches('\n').replace('\t', "    ")).unwrap_or_default();
                                let number_color = if row.kind == DiffTag::Equal { muted } else { fg };
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .h_full()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .when(side == 0, |d| d.border_r_1().border_color(divider))
                                    .when(line.is_some(), |d| d.bg(color))
                                    .child(div().w(gutter).flex_none().text_color(number_color).child(number))
                                    .child(
                                        div()
                                            .id(("diff-line", idx * 2 + side))
                                            .min_w_0()
                                            .flex_1()
                                            .overflow_x_scroll()
                                            .child(div().whitespace_nowrap().child(value)),
                                    )
                            }))
                    })
                    .collect()
            })
            .track_scroll(&self.scroll)
            .size_full()
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .child(
                div()
                    .flex()
                    .items_center()
                    .pr(px(jolt_ui::action_toolbar::INSET_X))
                    .bg(theme.color_or("Panel.background", 0x26282C))
                    .child(div().flex_1().child(toolbar))
                    .child(status),
            )
            .child(div().flex().border_b_1().border_color(divider).children(["From clipboard".to_string(), self.right.clone()].map(
                |title| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(jolt_ui::current_theme::list::row_height(theme))
                        .flex()
                        .items_center()
                        .justify_center()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(title)
                },
            )))
            .child(div().flex_1().min_h_0().children(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn align_changes_and_keep_line_numbers() {
        let data = Comparison::new("a\r\nβ\r\nc\r\nz".into(), "a\nc\nnew\nz".into());
        assert_eq!(data.changes, [1, 3]);
        assert_eq!(data.rows[1].sides, [Some(1), None]);
        assert_eq!(data.rows[3].sides, [None, Some(2)]);
        assert_eq!(data.line(0, 1), "β\n");
        assert_eq!(data.line(1, 3), "z");
        assert!(Comparison::new("a\r\n".into(), "a\n".into()).changes.is_empty());
        assert_eq!(Comparison::new(String::new(), "abc".into()).changes, [0]);
    }
}
