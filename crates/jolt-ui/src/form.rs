// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaTextFieldUI.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/DarculaNewUIUtil.kt
// - platform/platform-api/src/com/intellij/ui/components/ActionLink.kt (DefaultLinkButtonUI)
// - platform/platform-api/src/com/intellij/ui/dsl/builder/components/DslLabel.kt (comments)

//! The small parts of settings forms: a bordered text field (`DarculaTextFieldUI`), the context
//! help icon, a link (`ActionLink`), a comment (`DslLabel`) and a plain label, each with the size
//! and baseline the Kotlin UI DSL lays them out by.

use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    px,
};

use crate::text_field::{TextField, TextFieldStyle};
use crate::{ActiveTheme, FontMetrics};

/// A text field's height: 3 pixels of focus room around a 28 pixel body.
pub const FIELD_HEIGHT: f32 = 34.;
pub const FIELD_INSETS: f32 = 3.;
/// `TextField` margins (2, 9, 2, 6) inside the insets: the text starts 12 pixels in.
const FIELD_TEXT_X: f32 = 12.;
const FIELD_TEXT_RIGHT: f32 = 9.;

/// `JBTextField(columns)`'s preferred width: the columns of "m" and the focus room (IntelliJ's
/// four-column field is 50 pixels, its six-column one 72).
pub fn field_width(columns: usize, window: &Window, cx: &App) -> f32 {
    let theme = cx.theme();
    let font = crate::fonts::ui_font(&theme.ui_font_family);
    let m = f32::from(crate::text_metrics::java_string_width("m", &font, theme.ui_font_size, window));
    (columns as f32 * m + 2. * FIELD_INSETS).max(49.)
}

/// The style of a form's text field.
pub fn field_style(cx: &App) -> TextFieldStyle {
    let theme = cx.theme();
    TextFieldStyle {
        font: crate::fonts::ui_font(&theme.ui_font_family),
        font_size: theme.ui_font_size,
        color: theme.color_or("TextField.foreground", 0xD1D3D9),
        placeholder_color: theme.color_or("TextField.inactiveForeground", 0x73767C),
        selection: theme.color_or("TextField.selectionBackground", 0x2A4371),
        caret: theme.color_or("TextField.caretForeground", 0xBBBBBB),
        top_aligned: false,
        placeholder_only_focused: false,
    }
}

/// A text field with its border: a one pixel ring inside the focus room, two pixels in the focus
/// color when focused, filled with the field's background.
#[derive(IntoElement)]
pub struct BorderedField {
    field: Entity<TextField>,
    width: f32,
}

impl BorderedField {
    pub fn new(field: Entity<TextField>, width: f32) -> Self {
        Self { field, width }
    }
}

impl RenderOnce for BorderedField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.field.read(cx).is_focused(window);
        let style = field_style(cx);
        self.field.update(cx, |field, _| field.set_style(style));
        let theme = cx.theme();
        let width = self.width;
        let ring = if focused {
            div()
                .absolute()
                .left(px(FIELD_INSETS - 1.))
                .top(px(FIELD_INSETS - 1.))
                .w(px(width - 2. * FIELD_INSETS + 2.))
                .h(px(30.))
                .border_2()
                .border_color(theme.color_or("Component.focusColor", 0x3871E1))
        } else {
            div()
                .absolute()
                .left(px(FIELD_INSETS))
                .top(px(FIELD_INSETS))
                .w(px(width - 2. * FIELD_INSETS))
                .h(px(28.))
                .border_1()
                .border_color(theme.color_or("Component.borderColor", 0x40434A))
        };
        let field = self.field.clone();
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(FIELD_HEIGHT))
            .child(
                div()
                    .absolute()
                    .left(px(FIELD_INSETS))
                    .top(px(FIELD_INSETS))
                    .w(px(width - 2. * FIELD_INSETS))
                    .h(px(28.))
                    .rounded(px(4.))
                    .bg(theme.color_or("TextField.background", 0x191A1C)),
            )
            .child(ring.rounded(px(4.)))
            .child(
                div()
                    .absolute()
                    .left(px(FIELD_TEXT_X))
                    .top(px(FIELD_INSETS))
                    .w(px((width - FIELD_TEXT_X - FIELD_TEXT_RIGHT).max(0.)))
                    .h(px(28.))
                    .child(field.clone()),
            )
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| TextField::focus(&field, window, cx))
    }
}

/// The context help icon (`ContextHelpLabel`), 16 pixels.
pub fn context_help() -> AnyElement {
    div().flex_none().size(px(16.)).child(crate::icon("expui/general/questionMark.svg")).into_any_element()
}

/// Text placed on a baseline, in the UI font at `size`.
pub fn text_at(text: impl Into<SharedString>, x: f32, baseline: i32, size: gpui::Pixels, color: gpui::Hsla, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let metrics = FontMetrics::new(&theme.ui_font_family, size, gpui::FontWeight::NORMAL, cx);
    div()
        .absolute()
        .left(px(x))
        .top(metrics.top_for_baseline(baseline))
        .h(metrics.line_height())
        .line_height(metrics.line_height())
        .font(crate::fonts::ui_font(&theme.ui_font_family))
        .text_size(size)
        .text_color(color)
        .whitespace_nowrap()
        .child(text.into())
}
