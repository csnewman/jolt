// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/view/EditorPainter.java
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/view/EditorCaretPainter.java
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/view/EditorView.java (caret metrics)
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/EditorGutterComponentImpl.java (line numbers, separator)

//! A text editor: the gutter with line numbers, then the text, painted for the visible lines only
//! so the cost does not grow with the file.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, ContentMask, Context, Entity, FocusHandle, Focusable, Font, FontFeatures, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render, ScrollEvent,
    SharedString, ShapedLine, Styled, TextAlign, TextRun, Window, canvas, div, fill, point, px, size,
};
use jolt_ui::scrollbar::{self, Axis, ScrollRange, Scrollbar};
use jolt_ui::{ActiveTheme, FontMetrics, Theme, hsla};

use crate::document::Document;
use crate::error_stripe::{self, ErrorStripe};
use crate::gutter::{GutterLayout, string_width};
use crate::metrics::{DEFAULT_LINE_SPACING, EditorMetrics};

/// `CodeStyleDefaults.DEFAULT_TAB_SIZE`.
const TAB_SIZE: usize = 4;
/// `CodeStyleSettings.RIGHT_MARGIN`.
const RIGHT_MARGIN: usize = 120;
/// The `editor.caret.width` registry value.
const CARET_WIDTH: f32 = 2.;
/// `EditorSettingsExternalizable.BLINKING_RANGE`'s initial value.
const BLINK_PERIOD: Duration = Duration::from_millis(500);
/// `editor.gutter.linenumber.font.size.delta`'s default.
const LINE_NUMBER_FONT_SIZE_DELTA: f32 = -1.;
/// `editor.virtual.lines`: empty lines the editor can scroll past the end (`getAdditionalLinesCount`).
const VIRTUAL_LINES: f32 = 5.;
/// `EditorSettingsState.myAdditionalColumnsCount`: columns it can scroll past the widest line.
const ADDITIONAL_COLUMNS: f32 = 3.;
/// The room `EditorMarkupModelImpl` keeps above the error stripe for the inspection widget
/// (`statusIconSize`), which is not ported yet.
const STATUS_PANEL_HEIGHT: Pixels = px(18.);
/// Lines longer than this are shaped only where they are visible, treating each character as
/// one column; a minified file's single line can be megabytes long.
const LONG_LINE: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    /// A character index into the line.
    pub column: usize,
}

pub struct Editor {
    document: Arc<Document>,
    focus_handle: FocusHandle,
    scroll: Point<Pixels>,
    caret: Position,
    caret_shown: bool,
    blink_epoch: usize,
    /// The bounds of the last paint and the widest line painted so far, for scrolling.
    painted: Rc<Cell<(Bounds<Pixels>, Pixels)>>,
    stripe: Entity<ErrorStripe>,
    horizontal: Entity<Scrollbar>,
}

impl Focusable for Editor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// The colors the editor paints with, from the editor color scheme.
#[derive(Clone)]
struct Colors {
    text: Hsla,
    caret: Hsla,
    caret_row: Option<Hsla>,
    line_numbers: Hsla,
    line_number_on_caret_row: Option<Hsla>,
    separator: Option<Hsla>,
    right_margin: Option<Hsla>,
}

impl Colors {
    fn new(theme: &Theme) -> Self {
        let text = jolt_ui::current_theme::editor::foreground(theme);
        Self {
            text,
            caret: theme.scheme_color("CARET_COLOR").unwrap_or(text),
            caret_row: theme.scheme_color("CARET_ROW_COLOR"),
            line_numbers: theme.scheme_color("LINE_NUMBERS_COLOR").unwrap_or(text),
            line_number_on_caret_row: theme.scheme_color("LINE_NUMBER_ON_CARET_ROW_COLOR"),
            separator: theme.scheme_color("INDENT_GUIDE"),
            right_margin: theme.scheme_color("RIGHT_MARGIN_COLOR"),
        }
    }
}

/// Everything a paint needs, taken from the editor and theme when it renders.
struct Frame {
    document: Arc<Document>,
    scroll: Point<Pixels>,
    caret: Position,
    caret_visible: bool,
    colors: Colors,
    font: Font,
    font_size: Pixels,
    metrics: EditorMetrics,
    number_font_size: Pixels,
    number_metrics: FontMetrics,
    painted: Rc<Cell<(Bounds<Pixels>, Pixels)>>,
    vertical_range: Rc<Cell<ScrollRange>>,
    horizontal_range: Rc<Cell<ScrollRange>>,
}

impl Editor {
    pub fn new(document: Arc<Document>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        cx.on_focus(&focus_handle, window, |this, _, cx| this.restart_blink(cx)).detach();
        cx.on_blur(&focus_handle, window, |this, _, cx| {
            this.blink_epoch += 1;
            cx.notify();
        })
        .detach();
        let this = cx.weak_entity();
        let line_height = Self::metrics(cx).line_height_px();
        let stripe = cx.new(|_| {
            let this = this.clone();
            ErrorStripe::new(
                // `EditorScrollableIncrementProvider`: pages end on whole lines.
                move |range, up| {
                    let (y, h, lh) = (f32::from(range.offset), f32::from(range.viewport), f32::from(line_height));
                    px(if up { y - lh * ((y - h) / lh).floor() } else { lh * ((y + h) / lh).floor() - y })
                },
                move |offset, _, cx| {
                    this.update(cx, |editor, cx| {
                        editor.scroll.y = offset;
                        editor.clamp_scroll(cx);
                        cx.notify();
                    })
                    .ok();
                },
            )
        });
        let horizontal = cx.new(|_| {
            let this = this.clone();
            Scrollbar::new(Axis::Horizontal, true, move |offset, _, cx| {
                this.update(cx, |editor, cx| {
                    editor.scroll.x = offset;
                    editor.clamp_scroll(cx);
                    cx.notify();
                })
                .ok();
            })
        });
        Self {
            document,
            focus_handle,
            scroll: Point::default(),
            caret: Position::default(),
            caret_shown: true,
            blink_epoch: 0,
            painted: Rc::new(Cell::new((Bounds::default(), px(0.)))),
            stripe,
            horizontal,
        }
    }

    pub fn document(&self) -> &Arc<Document> {
        &self.document
    }

    pub fn caret(&self) -> Position {
        self.caret
    }

    /// Shows the caret and starts it blinking again, as a caret move does.
    fn restart_blink(&mut self, cx: &mut Context<Self>) {
        self.caret_shown = true;
        self.blink_epoch += 1;
        let epoch = self.blink_epoch;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK_PERIOD).await;
                let blinking = this.update(cx, |this, cx| {
                    if this.blink_epoch != epoch {
                        return false;
                    }
                    this.caret_shown = !this.caret_shown;
                    cx.notify();
                    true
                });
                if !matches!(blinking, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn metrics(cx: &App) -> EditorMetrics {
        let theme = cx.theme();
        let spacing = theme.editor_scheme().line_spacing().unwrap_or(DEFAULT_LINE_SPACING);
        EditorMetrics::new(&theme.editor_font_family, theme.editor_font_size, spacing, cx)
    }

    fn move_caret(&mut self, position: Position, cx: &mut Context<Self>) {
        let line = position.line.min(self.document.line_count().saturating_sub(1));
        let column = position.column.min(self.document.line_len(line));
        self.caret = Position { line, column };
        self.scroll_to_caret(cx);
        self.restart_blink(cx);
    }

    /// Scrolls just enough to show the caret line.
    fn scroll_to_caret(&mut self, cx: &App) {
        let line_height = Self::metrics(cx).line_height_px();
        let (bounds, _) = self.painted.get();
        let top = line_height * self.caret.line as f32;
        if top < self.scroll.y {
            self.scroll.y = top;
        } else if top + line_height > self.scroll.y + bounds.size.height && bounds.size.height > px(0.) {
            self.scroll.y = top + line_height - bounds.size.height;
        }
        self.clamp_scroll(cx);
    }

    fn clamp_scroll(&mut self, cx: &App) {
        let metrics = Self::metrics(cx);
        let (bounds, widest) = self.painted.get();
        let gutter = gutter_layout(&self.document, cx);
        let range = scroll_ranges(&self.document, &metrics, bounds, widest, px(gutter.width), self.scroll);
        self.scroll.y = self.scroll.y.clamp(px(0.), range.0.max_offset());
        self.scroll.x = self.scroll.x.clamp(px(0.), range.1.max_offset());
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = Self::metrics(cx).line_height_px();
        let delta = event.delta.pixel_delta(line_height);
        self.scroll.x -= delta.x;
        self.scroll.y -= delta.y;
        self.clamp_scroll(cx);
        cx.notify();
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        let metrics = Self::metrics(cx);
        let (bounds, _) = self.painted.get();
        let gutter = gutter_layout(&self.document, cx);
        let y = event.position.y - bounds.origin.y + self.scroll.y;
        let line = ((y / metrics.line_height_px()).floor().max(0.) as usize).min(self.document.line_count() - 1);
        let x = event.position.x - bounds.origin.x - px(gutter.width) + self.scroll.x;
        let column = column_for_x(&self.document, line, x, &metrics, window, cx);
        self.move_caret(Position { line, column }, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.shift {
            return;
        }
        let page = {
            let (bounds, _) = self.painted.get();
            ((bounds.size.height / Self::metrics(cx).line_height_px()).floor() as usize).max(1)
        };
        let Position { line, column } = self.caret;
        let last_line = self.document.line_count() - 1;
        let target = match (keystroke.key.as_str(), modifiers.platform) {
            ("left", false) if column > 0 => Position { line, column: column - 1 },
            ("left", false) if line > 0 => Position { line: line - 1, column: self.document.line_len(line - 1) },
            ("right", false) if column < self.document.line_len(line) => Position { line, column: column + 1 },
            ("right", false) if line < last_line => Position { line: line + 1, column: 0 },
            ("up", false) => Position { line: line.saturating_sub(1), column },
            ("down", false) => Position { line: (line + 1).min(last_line), column },
            ("home", false) | ("left", true) => Position { line, column: 0 },
            ("end", false) | ("right", true) => Position { line, column: self.document.line_len(line) },
            ("pageup", false) => Position { line: line.saturating_sub(page), column },
            ("pagedown", false) => Position { line: (line + page).min(last_line), column },
            ("up", true) => Position::default(),
            ("down", true) => Position { line: last_line, column: self.document.line_len(last_line) },
            _ => return,
        };
        cx.stop_propagation();
        self.move_caret(target, cx);
    }

    fn frame(&self, window: &Window, cx: &App) -> Frame {
        let theme = cx.theme();
        let metrics = Self::metrics(cx);
        let number_font_size = (theme.editor_font_size + px(LINE_NUMBER_FONT_SIZE_DELTA)).max(px(1.));
        Frame {
            document: self.document.clone(),
            scroll: self.scroll,
            caret: self.caret,
            caret_visible: self.caret_shown && self.focus_handle.is_focused(window),
            colors: Colors::new(theme),
            font: editor_font(&theme.editor_font_family),
            font_size: theme.editor_font_size,
            metrics,
            number_font_size,
            number_metrics: FontMetrics::new(&theme.editor_font_family, number_font_size, gpui::FontWeight::NORMAL, cx),
            painted: self.painted.clone(),
            vertical_range: self.stripe.read(cx).range(),
            horizontal_range: self.horizontal.read(cx).range(),
        }
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.frame(window, cx);
        let gutter = gutter_layout(&self.document, cx);
        let (stripe, horizontal) = (self.stripe.clone(), self.horizontal.clone());
        let legacy = scrollbar::style(cx) == scrollbar::Style::Legacy;
        let horizontal_space = self.horizontal.read(cx).takes_space(cx);
        div()
            .id("editor")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(move |_, _, cx| {
                stripe.update(cx, |stripe, cx| stripe.pane_mouse_moved(cx));
                horizontal.update(cx, |bar, cx| bar.pane_mouse_moved(cx));
            })
            .on_key_down(cx.listener(Self::on_key_down))
            // In the legacy style the horizontal bar is opaque and takes its height from the view.
            .child(
                div()
                    .size_full()
                    .pb(if horizontal_space { scrollbar::THICKNESS } else { px(0.) })
                    .child(canvas(|_, _, _| {}, move |bounds, _, window, cx| frame.paint(bounds, window, cx)).size_full()),
            )
            // The scroll pane's bars (`JBScrollPane.Layout`): the error stripe over the right of the
            // text below the status panel; the horizontal bar from the gutter to the stripe over
            // the text, or to the edge below it when opaque.
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top(STATUS_PANEL_HEIGHT)
                    .bottom(if horizontal_space { scrollbar::THICKNESS } else { px(0.) })
                    .w(error_stripe::WIDTH)
                    .child(self.stripe.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(gutter.width))
                    .right(if legacy { px(0.) } else { error_stripe::WIDTH })
                    .bottom_0()
                    .h(scrollbar::THICKNESS)
                    .child(self.horizontal.clone()),
            )
    }
}

impl Frame {
    fn paint(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let line_height = self.metrics.line_height_px();
        let line_count = self.document.line_count();
        let gutter = GutterLayout::new(string_width(self.number_advance(&line_count.to_string(), window)));
        let first = (self.scroll.y / line_height).floor().max(0.) as usize;
        let last = (((self.scroll.y + bounds.size.height) / line_height).ceil() as usize).min(line_count);
        let line_top = |line: usize| bounds.origin.y + line_height * line as f32 - self.scroll.y;
        let text_area = Bounds::from_corners(point(bounds.origin.x + px(gutter.width), bounds.origin.y), bounds.bottom_right());
        let text_x = text_area.origin.x - self.scroll.x;

        // The caret row, across the gutter and the text (`paintCaretRowBackground` and the caret
        // row attributes of `IterationState`).
        if let Some(color) = self.colors.caret_row
            && (first..last).contains(&self.caret.line)
        {
            window.paint_quad(fill(
                Bounds::new(point(bounds.origin.x, line_top(self.caret.line)), size(bounds.size.width, line_height)),
                color,
            ));
        }

        // The gutter's separator (`paintWhitespaceSeparator`).
        if let Some(color) = self.colors.separator {
            window.paint_quad(fill(
                Bounds::new(point(bounds.origin.x + px(gutter.separator_x), bounds.origin.y), size(px(1.), bounds.size.height)),
                color,
            ));
        }

        // The right margin (`paintRightMargin`): `(int)(left inset + margin * space width)`.
        if let Some(color) = self.colors.right_margin {
            let x = text_x + px((RIGHT_MARGIN as f32 * self.metrics.space_width).floor());
            if x >= text_area.origin.x {
                window.paint_quad(fill(Bounds::new(point(x, bounds.origin.y), size(px(1.), bounds.size.height)), color));
            }
        }

        // Line numbers, right-aligned in their area, on the text baseline (`doPaintLineNumbers`).
        let number_right = bounds.origin.x + px(gutter.line_numbers_x + gutter.line_numbers_width);
        for line in first..last {
            let text: SharedString = (line + 1).to_string().into();
            let color = match self.colors.line_number_on_caret_row {
                Some(color) if line == self.caret.line => color,
                _ => self.colors.line_numbers,
            };
            let shaped = self.shape(text, self.number_font_size, color, window);
            let width = px(string_width(f32::from(shaped.width)));
            let baseline = f32::from(line_top(line)) as i32 + self.metrics.ascent;
            let origin = point(number_right - width, px(0.) + self.number_metrics.top_for_baseline(baseline));
            shaped.paint(origin, self.number_metrics.line_height(), TextAlign::Left, None, window, cx).ok();
        }

        // The text, clipped to the area right of the gutter.
        let mut widest = px(0.);
        let text_metrics = self.metrics.font;
        let caret = window.with_content_mask(Some(ContentMask { bounds: text_area }), |window| {
            let mut caret_x = None;
            for line in first..last {
                let display = DisplayLine::new(&self.document, line, self.scroll.x, text_area.size.width, &self.metrics);
                let shaped = self.shape(display.text.clone().into(), self.font_size, self.colors.text, window);
                let x = text_x + display.x;
                widest = widest.max(display.x + shaped.width);
                let baseline = f32::from(line_top(line)) as i32 + self.metrics.ascent;
                let origin = point(x, text_metrics.top_for_baseline(baseline));
                shaped.paint(origin, text_metrics.line_height(), TextAlign::Left, None, window, cx).ok();
                if line == self.caret.line {
                    caret_x = Some(x + display.x_for_column(self.caret.column, &shaped, &self.metrics));
                }
            }
            caret_x
        });

        // The caret bar (`EditorCaretPainter`): a `CARET_WIDTH` bar the font's height tall, moved
        // half a device pixel left when not at the line start so it covers antialiased pixels.
        if self.caret_visible
            && let Some(mut x) = caret
        {
            if x > text_area.origin.x {
                x -= px(1. / window.scale_factor());
            }
            let top_overhang = text_metrics.height - self.metrics.line_height + self.metrics.descent - text_metrics.descent;
            let y = line_top(self.caret.line) - px(top_overhang as f32);
            window.with_content_mask(Some(ContentMask { bounds: text_area }), |window| {
                window.paint_quad(fill(
                    Bounds::new(point(x, y), size(px(CARET_WIDTH), px(text_metrics.height as f32))),
                    self.colors.caret,
                ));
            });
        }

        // The widest line seen so far: measuring every line of a giant file is not affordable.
        let widest = widest.max(self.painted.get().1);
        self.painted.set((bounds, widest));
        let (vertical, horizontal) =
            scroll_ranges(&self.document, &self.metrics, bounds, widest, px(gutter.width), self.scroll);
        self.vertical_range.set(vertical);
        self.horizontal_range.set(horizontal);
    }

    fn shape(&self, text: SharedString, font_size: Pixels, color: Hsla, window: &Window) -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(text, font_size, &[run], None)
    }

    fn number_advance(&self, text: &str, window: &Window) -> f32 {
        let text_system = window.text_system();
        let id = text_system.resolve_font(&self.font);
        text.chars()
            .map(|ch| text_system.advance(id, self.number_font_size, ch).map(|a| f32::from(a.width)).unwrap_or(0.))
            .sum()
    }
}

/// The vertical and horizontal scroll ranges (`EditorSizeManager.getPreferredSize`): the lines and
/// `VIRTUAL_LINES` more, the widest line and `ADDITIONAL_COLUMNS` more.
fn scroll_ranges(
    document: &Document,
    metrics: &EditorMetrics,
    bounds: Bounds<Pixels>,
    widest: Pixels,
    gutter_width: Pixels,
    scroll: Point<Pixels>,
) -> (ScrollRange, ScrollRange) {
    let line_height = metrics.line_height_px();
    let vertical = ScrollRange {
        content: line_height * (document.line_count() as f32 + VIRTUAL_LINES),
        viewport: bounds.size.height,
        offset: scroll.y,
    };
    let horizontal = ScrollRange {
        content: widest + px(ADDITIONAL_COLUMNS * metrics.space_width),
        viewport: (bounds.size.width - gutter_width).max(px(0.)),
        offset: scroll.x,
    };
    (vertical, horizontal)
}

/// The editor font with ligatures off: `AppEditorFontOptions.USE_LIGATURES` defaults to false.
fn editor_font(family: &SharedString) -> Font {
    Font {
        features: FontFeatures(Arc::new(vec![("calt".into(), 0), ("liga".into(), 0)])),
        ..gpui::font(family.clone())
    }
}

/// The gutter layout for a document, outside a paint.
fn gutter_layout(document: &Document, cx: &App) -> GutterLayout {
    let theme = cx.theme();
    let size = (theme.editor_font_size + px(LINE_NUMBER_FONT_SIZE_DELTA)).max(px(1.));
    let text_system = cx.text_system();
    let id = text_system.resolve_font(&editor_font(&theme.editor_font_family));
    let advance: f32 = document
        .line_count()
        .to_string()
        .chars()
        .map(|ch| text_system.advance(id, size, ch).map(|a| f32::from(a.width)).unwrap_or(0.))
        .sum();
    GutterLayout::new(string_width(advance))
}

/// A line as displayed: tabs expanded to the next tab stop. Long lines keep only the visible
/// columns, starting at `x`.
struct DisplayLine {
    text: String,
    /// Where the text starts, from the line start.
    x: Pixels,
    /// The first character of the source line in `text`.
    first_column: usize,
    /// The byte offset in `text` of each source character from `first_column`, and the end.
    starts: Vec<usize>,
    long: bool,
}

impl DisplayLine {
    fn new(document: &Document, line: usize, scroll_x: Pixels, width: Pixels, metrics: &EditorMetrics) -> Self {
        let len = document.line_len(line);
        let long = len > LONG_LINE;
        let (first_column, source) = if long {
            let first = (f32::from(scroll_x) / metrics.space_width).floor() as usize;
            let count = (f32::from(width) / metrics.space_width).ceil() as usize + 1;
            (first, document.line_slice(line, first, first + count))
        } else {
            (0, document.line(line))
        };
        let mut text = String::with_capacity(source.len());
        let mut starts = Vec::with_capacity(source.len() + 1);
        let mut column = 0;
        for ch in source.chars() {
            starts.push(text.len());
            if ch == '\t' {
                let spaces = TAB_SIZE - column % TAB_SIZE;
                text.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            } else {
                text.push(ch);
                column += 1;
            }
        }
        starts.push(text.len());
        let x = px(first_column as f32 * metrics.space_width);
        Self { text, x, first_column, starts, long }
    }

    /// The x of the caret before `column`, from the line start.
    fn x_for_column(&self, column: usize, shaped: &ShapedLine, metrics: &EditorMetrics) -> Pixels {
        if self.long && (column < self.first_column || column >= self.first_column + self.starts.len()) {
            return px(column as f32 * metrics.space_width);
        }
        let index = self.starts[(column - self.first_column).min(self.starts.len() - 1)];
        self.x + shaped.x_for_index(index)
    }

    /// The column nearest to `x`, from the line start.
    fn column_for_x(&self, x: Pixels, shaped: &ShapedLine) -> usize {
        let index = shaped.closest_index_for_x(x - self.x);
        let next = self.starts.partition_point(|&start| start < index);
        let column = match next {
            0 => 0,
            next if next < self.starts.len() && self.starts[next] == index => next,
            next if next >= self.starts.len() => self.starts.len() - 1,
            // Inside an expanded tab: the nearer side.
            next => {
                if index - self.starts[next - 1] <= self.starts[next] - index { next - 1 } else { next }
            }
        };
        self.first_column + column
    }
}

fn column_for_x(document: &Document, line: usize, x: Pixels, metrics: &EditorMetrics, window: &Window, cx: &App) -> usize {
    let theme = cx.theme();
    let display = DisplayLine::new(document, line, x.max(px(0.)), px(0.), metrics);
    let run = TextRun {
        len: display.text.len(),
        font: editor_font(&theme.editor_font_family),
        color: hsla(jolt_theme::Color::from_rgb(0)),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(display.text.clone().into(), theme.editor_font_size, &[run], None);
    display.column_for_x(x.max(px(0.)), &shaped).min(document.line_len(line))
}
