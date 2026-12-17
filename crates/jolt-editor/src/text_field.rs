// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ui/EditorTextField.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaEditorTextFieldBorder.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/DarculaUIUtil.java (doPaint)

//! A one-line text field holding an editor (`EditorTextField`): the editor in the look and feel's
//! text field font, inside `DarculaEditorTextFieldBorder`: the field's background and a square
//! one-pixel outline two pixels in, and while focused the focus ring outside it.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, Render, Styled, Window, canvas, div, px,
};
use jolt_ui::ActiveTheme;
use jolt_ui::java2d::{self, Segment, quad};

use crate::{Document, Editor};

/// `DarculaEditorTextFieldBorder.getBorderInsets`: the editor's room inside the border.
pub const INSET_Y: f32 = 6.;
pub const INSET_X: f32 = 8.;
/// `getVisualPaddings`: the focus room around the outline, which layouts leave out.
pub const VISUAL_PADDING: f32 = 3.;
/// `DarculaUIUtil.BW` (`Component.focusWidth`) and `LW`.
const FOCUS_WIDTH: f32 = 2.;
const LINE_WIDTH: f32 = 1.;

/// `DarculaUIUtil.Outline`: the field's validation state (`JComponent.outline`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    Error,
    Warning,
}

pub struct EditorTextField {
    editor: Entity<Editor>,
    outline: Option<Outline>,
}

impl EditorTextField {
    /// A one-line field holding `text`, in `TextField.font` (`setFontInheritedFromLAF`).
    pub fn new(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(Arc::new(Document::from_text(text)), window, cx);
            editor.set_embedded("", cx);
            editor.set_one_line(cx);
            let theme = cx.theme();
            let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
            let size = theme.ui_font_size;
            editor.set_field_font(font, size, cx);
            // `EditorTextField.setupTextFieldEditor`: `setLineCursorWidth(1)`.
            editor.set_line_cursor_width(1., cx);
            editor
        });
        cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        Self { editor, outline: None }
    }

    /// Shows a validation outline in place of the border (`ComponentValidator` sets
    /// `JComponent.outline`), or none.
    pub fn set_outline(&mut self, outline: Option<Outline>, cx: &mut Context<Self>) {
        if self.outline != outline {
            self.outline = outline;
            cx.notify();
        }
    }

    pub fn editor(&self) -> &Entity<Editor> {
        &self.editor
    }

    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text()
    }

    /// The field's height: a line of the font inside the insets.
    pub fn height(cx: &App) -> f32 {
        let theme = cx.theme();
        let metrics = jolt_ui::FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        metrics.height as f32 + 2. * INSET_Y
    }

    /// The text's baseline from the field's top.
    pub fn baseline(cx: &App) -> i32 {
        let theme = cx.theme();
        let metrics = jolt_ui::FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        INSET_Y as i32 + metrics.ascent
    }
}

impl Focusable for EditorTextField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

/// `DarculaUIUtil.doPaint` with no arc: the ring between a rectangle with corners of the focus
/// width (quadratic curves) and the one the focus and line widths inside it.
fn focus_ring(x: f32, y: f32, width: f32, height: f32) -> Vec<Segment> {
    let arc = FOCUS_WIDTH;
    let mut path = Vec::new();
    let mut rounded = |inset: f32| {
        let (left, top, right, bottom) = (x + inset, y + inset, x + width - inset, y + height - inset);
        let (corner_x, corner_y) = (x + arc, y + arc);
        let (far_x, far_y) = (x + width - arc, y + height - arc);
        path.push(Segment::Move(far_x, top));
        path.push(quad((far_x, top), (right, top), (right, corner_y)));
        path.push(Segment::Line(right, far_y));
        path.push(quad((right, far_y), (right, bottom), (far_x, bottom)));
        path.push(Segment::Line(corner_x, bottom));
        path.push(quad((corner_x, bottom), (left, bottom), (left, far_y)));
        path.push(Segment::Line(left, corner_y));
        path.push(quad((left, corner_y), (left, top), (corner_x, top)));
        path.push(Segment::Close);
    };
    rounded(0.);
    rounded(FOCUS_WIDTH + LINE_WIDTH);
    path
}

impl Render for EditorTextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.editor.focus_handle(cx).contains_focused(window, cx);
        let theme = cx.theme();
        let background = theme.color_or("TextField.background", 0x191A1C);
        // `DarculaUIUtil.getOutlineColor`.
        let outline = if focused { theme.color_or("Component.focusedBorderColor", 0x3871E1) } else { theme.color_or("Component.borderColor", 0x40434A) };
        // `Outline.setGraphicsColor`: a validation outline in its colors, focused or not; else
        // the focus ring while focused.
        let ring = match self.outline {
            Some(Outline::Error) if focused => Some(theme.color_or("Component.errorFocusColor", 0xE55765)),
            Some(Outline::Error) => Some(theme.color_or("Component.inactiveErrorFocusColor", 0x8C3A42)),
            Some(Outline::Warning) if focused => Some(theme.color_or("Component.warningFocusColor", 0xE2A53A)),
            Some(Outline::Warning) => Some(theme.color_or("Component.inactiveWarningFocusColor", 0x86661C)),
            None => focused.then(|| theme.color_or("Component.focusColor", 0x3871E1)),
        };
        // An outline replaces the border line.
        let border_line = self.outline.is_none();
        // The border paints inside a pixel of the field; the outline the focus width in from that.
        let edge = 1.;
        let inner = edge + FOCUS_WIDTH;
        div()
            .relative()
            .size_full()
            .child(div().absolute().top(px(inner)).left(px(inner)).bottom(px(inner)).right(px(inner)).bg(background))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        if let Some(color) = ring {
                            let x = f32::from(bounds.origin.x) + edge;
                            let y = f32::from(bounds.origin.y) + edge;
                            let width = f32::from(bounds.size.width) - 2. * edge;
                            let height = f32::from(bounds.size.height) - 2. * edge;
                            java2d::fill_even_odd(&focus_ring(x, y, width, height), color, bounds, window, cx);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(border_line.then(|| {
                div()
                    .absolute()
                    .top(px(inner))
                    .left(px(inner))
                    .bottom(px(inner))
                    .right(px(inner))
                    .border(px(LINE_WIDTH))
                    .border_color(outline)
            }))
            .child(div().absolute().top(px(INSET_Y)).left(px(INSET_X)).bottom(px(INSET_Y)).right(px(INSET_X)).child(self.editor.clone()))
    }
}
