// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-api/src/com/intellij/ui/table/JBTable.java
// - platform/platform-api/src/com/intellij/ui/table/TableView.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/DarculaTableHeaderUI.java
// - platform/core-ui/src/ui/TableCellState.java
// - platform/platform-api/src/com/intellij/ui/hover/TableHoverListener.java

//! A table with a header (`JBTable` in its scroll pane): the header's column names over the rows,
//! one row selected at a time, the hovered row highlighted, the columns sharing the width as a
//! `JTable` shares it, and the empty text over a table with no rows.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement,
    KeyBinding, MouseButton, MouseDownEvent, ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, actions,
    canvas, div, px,
};

use crate::colored_text::ColoredCell;
use crate::current_theme::table;
use crate::scrollbar::{self, Axis, ScrollRange, Scrollbar};
use crate::uniform_list::{ScrollStrategy, UniformListScrollHandle, uniform_list};
use crate::{ActiveTheme, FontMetrics};

actions!(table, [SelectPreviousRow, SelectNextRow, SelectNextRowCell]);

const KEY_CONTEXT: &str = "JoltTable";

/// `BasicTableUI`'s keys for a table that selects rows: up and down, and Enter, which moves to the
/// next row (`selectNextRowCell`) and from the last back to the first.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPreviousRow, Some(KEY_CONTEXT)),
        KeyBinding::new("down", SelectNextRow, Some(KEY_CONTEXT)),
        KeyBinding::new("enter", SelectNextRowCell, Some(KEY_CONTEXT)),
    ]);
}

/// The default renderer's `JLabel` border merged with `JBTableHeader`'s indent
/// (`JBUI.Borders.empty(0, 8)`): the header text's left inset.
const HEADER_TEXT_INSET: f32 = 8.;
/// Table.cellNoFocusBorder (Darcula and IntelliJ themes).
pub const CELL_INSET: f32 = 3.;

/// A column: its name in the header and its preferred width (`TableColumn.setPreferredWidth`).
#[derive(Clone)]
pub struct TableColumn {
    pub name: SharedString,
    pub preferred_width: f32,
}

impl TableColumn {
    pub fn new(name: impl Into<SharedString>, preferred_width: f32) -> Self {
        Self { name: name.into(), preferred_width }
    }
}

/// A cell's state for its renderer (`TableCellState`).
#[derive(Clone, Copy)]
pub struct CellState {
    pub selected: bool,
    /// The text color: the selection's while selected (`RenderingUtil.getForeground`).
    pub foreground: Hsla,
}

pub enum TableEvent {
    SelectionChanged(Option<usize>),
    DoubleClicked(usize),
}

type Renderer = dyn Fn(usize, usize, CellState, &mut Window, &mut App) -> AnyElement;

pub struct Table {
    columns: Vec<TableColumn>,
    editable: bool,
    fixed_first: Option<f32>,
    row_count: usize,
    selected: Option<usize>,
    hovered: Option<usize>,
    /// `setVisibleRowCount`: the rows the preferred height makes room for.
    visible_row_count: usize,
    /// `setPreferredScrollableViewportSize`'s width.
    viewport_width: f32,
    empty_text: SharedString,
    renderer: Rc<Renderer>,
    /// The rows' size at the last layout, for the column widths and the empty text.
    size: gpui::Size<f32>,
    focus_handle: FocusHandle,
    scroll_handle: UniformListScrollHandle,
    scrollbar: Entity<Scrollbar>,
}

impl EventEmitter<TableEvent> for Table {}

impl Focusable for Table {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Table {
    /// A table of `columns` whose cells `renderer` draws, given the row, the column and the cell's
    /// state.
    pub fn new(
        columns: Vec<TableColumn>,
        renderer: impl Fn(usize, usize, CellState, &mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroll_handle = UniformListScrollHandle::new();
        let scrollbar = {
            let handle = scroll_handle.clone();
            let this = cx.weak_entity();
            cx.new(move |_| {
                Scrollbar::new(Axis::Vertical, false, move |offset, _, cx| {
                    let base = handle.0.borrow().base_handle.clone();
                    let current = base.offset();
                    base.set_offset(gpui::point(current.x, -offset));
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
            })
        };
        let viewport_width = columns.iter().map(|column| column.preferred_width).sum();
        Self {
            columns,
            editable: false,
            fixed_first: None,
            row_count: 0,
            selected: None,
            hovered: None,
            visible_row_count: 4,
            viewport_width,
            // `StatusText.getDefaultEmptyText`.
            empty_text: "Nothing to show".into(),
            renderer: Rc::new(renderer),
            size: gpui::Size::default(),
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll_handle,
            scrollbar,
        }
    }

    /// The model's rows changed (`fireTableDataChanged`): the selection is cleared.
    pub fn set_row_count(&mut self, rows: usize, cx: &mut Context<Self>) {
        self.row_count = rows;
        self.hovered = None;
        if self.selected.take().is_some() {
            cx.emit(TableEvent::SelectionChanged(None));
        }
        cx.notify();
    }

    pub fn set_columns(&mut self, columns: Vec<TableColumn>, cx: &mut Context<Self>) {
        self.columns = columns;
        cx.notify();
    }

    pub fn set_visible_row_count(&mut self, rows: usize) {
        self.visible_row_count = rows;
    }

    pub fn set_viewport_width(&mut self, width: f32) {
        self.viewport_width = width;
    }

    /// TableView adds Table.cellNoFocusBorder to ColumnInfo.getWidth.
    pub fn fixed_first_column(&mut self, width: f32) {
        // TableView also includes two pixels for vertical grid lines.
        self.fixed_first = Some(width + 2. * CELL_INSET + 2.);
    }

    /// JTextField cell editors retain focus when the enclosing row is selected.
    pub fn editable(&mut self) {
        self.editable = true;
    }
    fn effective_height(&self, cx: &App) -> f32 {
        if self.editable { crate::form::FIELD_HEIGHT + 1. } else { Self::row_height(cx) }
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let row = row.filter(|row| *row < self.row_count);
        if row != self.selected {
            self.selected = row;
            if let Some(row) = row {
                self.scroll_handle.scroll_to_item(row, ScrollStrategy::Nearest);
            }
            cx.emit(TableEvent::SelectionChanged(row));
            cx.notify();
        }
    }

    /// `JBTable.getRowHeight`: the tallest renderer's (a colored cell's), at least the label font's
    /// height and `Table.rowHeight`.
    pub fn row_height(cx: &App) -> f32 {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        ColoredCell::preferred_height(cx).max(metrics.height as f32).max(table::row_height(theme))
    }

    /// The header's height (`DarculaTableHeaderUI.getPreferredSize`): the renderer's (a label in
    /// the header font), at least `TableHeader.height`.
    pub fn header_height(cx: &App) -> f32 {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        (metrics.height as f32).max(table::header_height(theme))
    }

    /// The scroll pane's preferred size: the header over the rows' preferred viewport
    /// (`JBTable.getPreferredScrollableViewportSize` with the decorator's `FORCE_VISIBLE_ROW_COUNT_KEY`):
    /// the rows there are, and `Table.rowHeight` for each missing up to the visible count.
    pub fn preferred_size(&self, cx: &App) -> gpui::Size<f32> {
        let rows = if self.row_count == 0 {
            // JBTable.getPreferredScrollableViewportSize adds another half
            // row for ide.preferred.scrollable.viewport.extra.space.
            let height = table::row_height(cx.theme());
            height * self.visible_row_count as f32 + (height / 2.).floor()
        } else {
            let row_height = self.effective_height(cx);
            row_height * self.visible_row_count as f32
                + if self.row_count > self.visible_row_count { (row_height / 2.).floor() } else { 0. }
        };
        gpui::size(self.viewport_width, Self::header_height(cx) + rows)
    }

    /// The columns' widths in a table `width` wide (`JTable.doLayout` with
    /// `AUTO_RESIZE_SUBSEQUENT_COLUMNS` and no column resized).
    fn column_widths(&self, width: f32) -> Vec<f32> {
        if let Some(first) = self.fixed_first
            && self.columns.len() == 2
        {
            return vec![first, (width - first).max(0.)];
        }
        let preferred: Vec<i64> = self.columns.iter().map(|column| column.preferred_width as i64).collect();
        resize_columns(&preferred, width as i64).into_iter().map(|width| width as f32).collect()
    }

    fn select_previous_row(&mut self, _: &SelectPreviousRow, _: &mut Window, cx: &mut Context<Self>) {
        let row = self.selected.map_or(0, |row| row.saturating_sub(1));
        self.select(Some(row), cx);
    }

    fn select_next_row(&mut self, _: &SelectNextRow, _: &mut Window, cx: &mut Context<Self>) {
        let row = self.selected.map_or(0, |row| (row + 1).min(self.row_count.saturating_sub(1)));
        self.select(Some(row), cx);
    }

    fn select_next_row_cell(&mut self, _: &SelectNextRowCell, _: &mut Window, cx: &mut Context<Self>) {
        let row = self.selected.map_or(0, |row| if row + 1 < self.row_count { row + 1 } else { 0 });
        self.select(Some(row), cx);
    }

    fn mouse_down(&mut self, row: usize, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editable {
            cx.stop_propagation();
        } else {
            window.focus(&self.focus_handle, cx);
        }
        self.select(Some(row), cx);
        // `DoubleClickListener`.
        if event.click_count == 2 {
            cx.emit(TableEvent::DoubleClicked(row));
        }
    }

    fn render_header(&self, widths: &[f32], cx: &App) -> AnyElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let height = Self::header_height(cx);
        let total: f32 = widths.iter().sum();
        let separator = table::header_separator(theme);
        // The cells are laid out a pixel shorter, above the bottom separator.
        let cell_height = height as i32 - 1;
        let top = metrics.top_for_baseline(metrics.label_baseline(0, cell_height));
        let mut x = 0.;
        let mut cells = Vec::new();
        for (index, (column, width)) in self.columns.iter().zip(widths).enumerate() {
            // Each column but the first starts with a separator, a pixel in from the top and
            // bottom of the cell.
            if index > 0 {
                cells.push(
                    div().absolute().left(px(x)).top(px(1.)).w(px(1.)).h(px((cell_height - 2) as f32)).bg(separator).into_any_element(),
                );
            }
            cells.push(
                div()
                    .absolute()
                    .left(px(x + HEADER_TEXT_INSET))
                    .top(top)
                    .w(px((width - 2. * HEADER_TEXT_INSET).max(0.)))
                    .overflow_hidden()
                    .line_height(metrics.line_height())
                    .whitespace_nowrap()
                    .child(column.name.clone())
                    .into_any_element(),
            );
            x += width;
        }
        div()
            .relative()
            .flex_none()
            .h(px(height))
            .w_full()
            .text_color(table::header_foreground(theme))
            .child(div().absolute().top_0().left_0().w(px(total)).h(px(height)).bg(table::header_background(theme)))
            .child(div().absolute().left_0().top(px(height - 1.)).w(px(total)).h(px(1.)).bg(table::header_bottom_separator(theme)))
            .children(cells)
            .into_any_element()
    }

    fn render_row(&self, index: usize, widths: &[f32], focused: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let selected = self.selected == Some(index);
        let background = if selected {
            Some(table::selection_background(theme, focused))
        } else if self.hovered == Some(index) {
            Some(table::hover_background(theme))
        } else {
            None
        };
        let state = CellState {
            selected,
            foreground: if selected { table::selection_foreground(theme, focused) } else { table::foreground(theme) },
        };
        let height = self.effective_height(cx);
        let renderer = self.renderer.clone();
        let mut x = 0.;
        let mut cells = Vec::new();
        for (column, width) in widths.iter().enumerate() {
            let cell = renderer(index, column, state, window, cx);
            cells.push(div().absolute().top_0().left(px(x)).w(px(*width)).h(px(height)).overflow_hidden().child(cell).into_any_element());
            x += width;
        }
        div()
            .id(("table-row", index))
            .relative()
            .w_full()
            .h(px(height))
            .when_some(background, |row, background| row.bg(background))
            .children(cells)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.hovered = Some(index);
                } else if this.hovered == Some(index) {
                    this.hovered = None;
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| this.mouse_down(index, event, window, cx)),
            )
            .into_any_element()
    }
}

/// `JTable.doLayout`'s sharing of `target` among columns of `preferred` widths (between a least
/// width of 15, `TableColumn`'s, and no most): growing, each column in turn takes its share of
/// what is still to share in proportion to its room to grow; shrinking, in proportion to its room
/// to shrink. Each share is rounded.
fn resize_columns(preferred: &[i64], target: i64) -> Vec<i64> {
    const MIN_WIDTH: i64 = 15;
    const MAX_WIDTH: i64 = i32::MAX as i64;
    let total: i64 = preferred.iter().sum();
    let (lower, upper): (Vec<i64>, Vec<i64>) = if target < total {
        (preferred.iter().map(|width| MIN_WIDTH.min(*width)).collect(), preferred.to_vec())
    } else {
        (preferred.to_vec(), preferred.iter().map(|_| MAX_WIDTH).collect())
    };
    let (mut total_lower, mut total_upper): (i64, i64) = (lower.iter().sum(), upper.iter().sum());
    let mut target = target.clamp(total_lower, total_upper);
    let mut widths = Vec::with_capacity(preferred.len());
    for (lower, upper) in lower.iter().zip(&upper) {
        let width = if total_lower == total_upper {
            *lower
        } else {
            let share = (target - total_lower) as f64 / (total_upper - total_lower) as f64;
            (*lower as f64 + share * (upper - lower) as f64).round() as i64
        };
        widths.push(width);
        target -= width;
        total_lower -= lower;
        total_upper -= upper;
    }
    widths
}

impl Render for Table {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.contains_focused(window, cx);
        let theme = cx.theme();
        let widths = self.column_widths(self.size.width);
        let header = self.render_header(&widths, cx);
        let range = self.scrollbar.read(cx).range();
        let handle = self.scroll_handle.clone();
        let scrollbar = self.scrollbar.clone();
        let bar_room = if self.scrollbar.read(cx).takes_space(cx) { scrollbar::THICKNESS } else { px(0.) };
        let this = cx.weak_entity();
        let status = (self.row_count == 0).then(|| {
            let rows = self.size;
            crate::status_text::status_text(self.empty_text.clone(), rows, true, window, cx)
        });
        let row_widths = widths.clone();
        div()
            .id("table")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(table::background(theme))
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_previous_row))
            .on_action(cx.listener(Self::select_next_row))
            .on_action(cx.listener(Self::select_next_row_cell))
            .on_mouse_move(move |_, _, cx| scrollbar.update(cx, |bar, cx| bar.pane_mouse_moved(cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, window, cx| window.focus(&this.focus_handle, cx)))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        uniform_list(
                            "table-rows",
                            self.row_count,
                            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                                range.map(|index| this.render_row(index, &row_widths, focused, window, cx)).collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&self.scroll_handle)
                        .mr(bar_room)
                        .size_full(),
                    )
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                let size = gpui::size(f32::from(bounds.size.width), f32::from(bounds.size.height));
                                this.update(cx, |table, cx| {
                                    if table.size != size {
                                        table.size = size;
                                        cx.notify();
                                    }
                                })
                                .ok();
                            },
                            move |bounds, _, _, _| {
                                let base = handle.0.borrow().base_handle.clone();
                                let viewport = bounds.size.height;
                                range.set(ScrollRange { content: viewport + base.max_offset().y, viewport, offset: -base.offset().y });
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .children(status)
                    .child(scrollbar::overlay(&self.scrollbar, Axis::Vertical, false)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_shares_evenly() {
        // The remotes table: Name 75 and URL 250 in a 335 wide view take 5 more each.
        assert_eq!(resize_columns(&[75, 250], 335), vec![80, 255]);
        assert_eq!(resize_columns(&[75, 250], 325), vec![75, 250]);
    }

    #[test]
    fn shrinking_follows_the_room_to_shrink() {
        // 65 and 235 above the least width: 25 less splits 65:235.
        let widths = resize_columns(&[80, 250], 305);
        assert_eq!(widths.iter().sum::<i64>(), 305);
        assert_eq!(widths, vec![75, 230]);
    }
}
