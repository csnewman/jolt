// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ui/TextIcon.java.

//! Text drawn as an icon (`TextIcon`): its ink's pixel bounds and a pixel of padding around them
//! (`getPixelBoundsWithPadding`), inside insets, over a rounded background.

use gpui::{App, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Styled, Window, div, px};

use crate::text_metrics::pixel_bounds;
use crate::{ActiveTheme, FontMetrics};

/// The padding `getPixelBoundsWithPadding` adds at each side of the ink.
const PADDING: f32 = 1.;

#[derive(IntoElement, Clone)]
pub struct TextIcon {
    text: SharedString,
    size: Pixels,
    foreground: Hsla,
    background: Hsla,
    /// `myInsets`: top, left, bottom, right.
    insets: (f32, f32, f32, f32),
    /// `setRound`: the corners' arc, across.
    round: f32,
}

impl TextIcon {
    /// Text in the UI font at `size`.
    pub fn new(text: impl Into<SharedString>, size: Pixels, foreground: Hsla, background: Hsla) -> Self {
        Self { text: text.into(), size, foreground, background, insets: (0., 0., 0., 0.), round: 0. }
    }

    pub fn insets(mut self, insets: f32) -> Self {
        self.insets = (insets, insets, insets, insets);
        self
    }

    /// `setInsets(top, left, bottom, right)`.
    pub fn insets_sides(mut self, top: f32, left: f32, bottom: f32, right: f32) -> Self {
        self.insets = (top, left, bottom, right);
        self
    }

    pub fn round(mut self, round: f32) -> Self {
        self.round = round;
        self
    }

    fn text_bounds(&self, window: &Window, cx: &App) -> Option<gpui::Bounds<f32>> {
        let font = crate::fonts::ui_font(&cx.theme().ui_font_family);
        pixel_bounds(&self.text, &font, self.size, window).map(|ink| {
            gpui::Bounds::new(
                gpui::point(ink.origin.x - PADDING, ink.origin.y - PADDING),
                gpui::size(ink.size.width + 2. * PADDING, ink.size.height + 2. * PADDING),
            )
        })
    }

    /// `getIconWidth` and `getIconHeight`: the padded text bounds and the insets.
    pub fn icon_size(&self, window: &Window, cx: &App) -> gpui::Size<f32> {
        self.text_bounds(window, cx).map_or(gpui::size(0., 0.), |bounds| {
            let (top, left, bottom, right) = self.insets;
            gpui::size(left + bounds.size.width + right, top + bounds.size.height + bottom)
        })
    }
}

impl RenderOnce for TextIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(bounds) = self.text_bounds(window, cx) else { return div() };
        let size = self.icon_size(window, cx);
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, self.size, gpui::FontWeight::NORMAL, cx);
        // `paintIcon`: the text drawn at the bounds' negated origin, inside the insets.
        let (x, baseline) = (self.insets.1 - bounds.origin.x, self.insets.0 - bounds.origin.y);
        div().relative().flex_none().w(px(size.width)).h(px(size.height)).rounded(px(self.round / 2.)).bg(self.background).child(
            div()
                .absolute()
                .left(px(x))
                .top(metrics.top_for_baseline(baseline as i32))
                .line_height(metrics.line_height())
                .font(crate::fonts::ui_font(&theme.ui_font_family))
                .text_size(self.size)
                .text_color(self.foreground)
                .whitespace_nowrap()
                .child(self.text),
        )
    }
}
