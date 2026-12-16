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

use crate::text_metrics::FontMetrics;
use crate::{ActiveTheme as _, icon};

/// The component's border insets (`DarculaTextBorder.getBorderInsets`): the box is drawn this far in.
pub const BORDER_INSET: f32 = 3.;
/// `SearchTextField`'s height in the New UI.
pub const FIELD_HEIGHT: f32 = 28.;
/// The whole component's height: the box (the field and its 1 pixel content insets) and the
/// border insets around it.
pub const HEIGHT: f32 = FIELD_HEIGHT + 2. + 2. * BORDER_INSET;

/// The text field's margin (`DarculaTextFieldUI.getDefaultMargins` for a field whose border is
/// not a `DarculaTextBorderNew`; `SearchFieldWithExtension` empties it).
const MARGIN_LEFT: f32 = 6.;
const MARGIN_TOP: f32 = 2.;
/// The search icon and its holder: `IconHolder.setIcon` adds the New UI's inset of 1 around the
/// icon (the extension is not focusable, so no focus border).
const ICON_SIZE: f32 = 16.;
const ICON_HOLDER: f32 = ICON_SIZE + 2.;
/// `getSearchIconGap`, and `JTextField.Search.Gap`, which `SearchTextField` sets
/// (`getAfterIconOffset`).
const SEARCH_ICON_GAP: f32 = 2.;
const AFTER_ICON_OFFSET: f32 = 4.;

/// `updateIconsLayout`: the holder at the margin's left, centered in the height inside the margin,
/// the icon centered in the holder (`paintHolder`, halves as integers).
const ICON_X: f32 = MARGIN_LEFT + ((ICON_HOLDER - ICON_SIZE) as i32 / 2) as f32;
const ICON_Y: f32 =
    MARGIN_TOP + ((FIELD_HEIGHT - 2. * MARGIN_TOP - ICON_HOLDER) as i32 / 2) as f32 + ((ICON_HOLDER - ICON_SIZE) as i32 / 2) as f32;
/// The editable area starts after the holder, the icon gap and the offset; the empty text
/// (`TextComponentEmptyText`, a `StatusText`) a pixel further, as `TextField::set_empty_text` lays
/// it out.
const TEXT_X: f32 = MARGIN_LEFT + ICON_HOLDER + SEARCH_ICON_GAP + AFTER_ICON_OFFSET + 1.;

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
        let search_icon = if self.history { "expui/inline/searchHistory.svg" } else { "expui/general/search.svg" };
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
                        .child(div().absolute().left(px(ICON_X)).top(px(ICON_Y)).child(icon(search_icon)))
                        .child(
                            div()
                                .absolute()
                                .left(px(TEXT_X))
                                // `TextField::set_empty_text`: inside the margin, less the colored
                                // component's ipad, a pixel lower.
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
