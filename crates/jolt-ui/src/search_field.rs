// Copyright 2000-2024 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ui/components/SearchFieldWithExtension.kt
// - platform/platform-api/src/com/intellij/ui/SearchTextField.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/TextFieldWithPopupHandlerUI.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaTextFieldUI.java (getDefaultMargins)
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaTextBorder.java (getBorderInsets)

//! `SearchFieldWithExtension`: a search field (`SearchTextField`, its search icon, with the history
//! arrow when it keeps a history, and its placeholder) and an extension at its right end, such as
//! the log's text filter options, in one bordered box.

use gpui::{AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled, Window, div, prelude::*, px};

use crate::field_extensions::{self, Extension};
use crate::text_metrics::FontMetrics;
use crate::ActiveTheme as _;

/// The component's border insets (`DarculaTextBorder.getBorderInsets`): the box is drawn this far in.
pub const BORDER_INSET: f32 = 3.;
/// `SearchTextField`'s height in the New UI.
pub const FIELD_HEIGHT: f32 = 28.;
/// The content panel's insets, 1 around (`verticalContentInset` and the sides), where the box's
/// border runs.
pub const CONTENT_INSET: f32 = 1.;
/// The whole component's height: the box (the field and its content insets) and the border insets
/// around it.
pub const HEIGHT: f32 = FIELD_HEIGHT + 2. * CONTENT_INSET + 2. * BORDER_INSET;
/// `SearchTextField`'s columns (`setColumns(15)`).
const COLUMNS: f32 = 15.;

/// The search field's preferred width: `JTextField.getPreferredSize` makes a field with columns as
/// wide as that many 'm's (`getColumnWidth`), its empty border adding nothing.
pub fn field_preferred_width(window: &Window, cx: &App) -> f32 {
    let theme = cx.theme();
    let font = crate::fonts::ui_font(&theme.ui_font_family);
    COLUMNS * f32::from(crate::text_metrics::java_string_width("m", &font, theme.ui_font_size, window))
}

/// The component's preferred width with an extension `extension` wide (`BorderLayout`: the
/// field, the extension, the insets).
pub fn preferred_width(extension: f32, window: &Window, cx: &App) -> f32 {
    2. * BORDER_INSET + 2. * CONTENT_INSET + field_preferred_width(window, cx) + extension
}

/// The text field's default margins (`DarculaTextFieldUI.getDefaultMargins` for a field whose
/// border is not a `DarculaTextBorderNew`: `SearchFieldWithExtension` empties it).
fn margins() -> gpui::Edges<gpui::Pixels> {
    gpui::Edges { top: px(2.), left: px(6.), bottom: px(2.), right: px(6.) }
}

#[derive(IntoElement)]
pub struct SearchFieldWithExtension {
    placeholder: SharedString,
    history: bool,
    extension: Vec<AnyElement>,
}

impl SearchFieldWithExtension {
    pub fn new(placeholder: impl Into<SharedString>) -> Self {
        Self { placeholder: placeholder.into(), history: false, extension: Vec::new() }
    }

    /// Whether the field keeps a search history, which its icon's arrow opens.
    pub fn history(mut self, history: bool) -> Self {
        self.history = history;
        self
    }

    /// The components at the field's right end.
    pub fn extension(mut self, element: impl IntoElement) -> Self {
        self.extension.push(element.into_any_element());
        self
    }
}

impl RenderOnce for SearchFieldWithExtension {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let border = theme.color_or("Component.borderColor", 0x40434A);
        // `DarculaSearchFieldWithExtensionBorder`: the text field's background inside the border.
        let background = theme.color_opt("TextField.background");
        let radius = px(theme.int("Component.arc", 8) as f32 / 2.);
        let info = crate::current_theme::window::info_foreground(theme);
        // The field has no insets of its own; the box's border runs in its content insets.
        let search = Extension::search(self.history);
        let layout = field_extensions::layout(0., FIELD_HEIGHT, 0., margins(), std::slice::from_ref(&search));
        let holder = layout.holders[0];
        div().size_full().p(px(BORDER_INSET)).child(
            div()
                .size_full()
                .flex()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .when_some(background, |d, background| d.bg(background))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .children(field_extensions::render_holder("search-icon", &search, holder))
                        .child(
                            div()
                                .absolute()
                                // The empty text (`TextComponentEmptyText`, a `StatusText`) as
                                // `TextField::set_empty_text` lays it out: a pixel into the text
                                // area, and inside the margin less the colored component's ipad, a
                                // pixel lower.
                                .left(px(layout.text_left + 1.))
                                .top(metrics.top_for_baseline(1 + metrics.colored_component_baseline(FIELD_HEIGHT as i32 - 2)))
                                .line_height(metrics.line_height())
                                .whitespace_nowrap()
                                .text_color(info)
                                .child(self.placeholder),
                        ),
                )
                .child(div().flex_none().h_full().flex().items_center().children(self.extension)),
        )
    }
}
