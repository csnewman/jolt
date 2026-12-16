// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-api/src/com/intellij/util/ui/StatusText.java
// - platform/platform-api/src/com/intellij/ui/SimpleColoredComponent.java (the fragment's size)

//! The text an empty component shows over itself (`StatusText`, a tree's or list's empty text):
//! a `SimpleColoredComponent` in the grayed attributes, centered horizontally and a third of the
//! way down (`showAboveCenter`), or halfway down.

use gpui::{AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Size, Styled, Window, div, px};

use crate::colored_text::{IPAD_LEFT, TEXT_BORDER};
use crate::current_theme::window as window_theme;
use crate::text_metrics::java_string_width;
use crate::{ActiveTheme, FontMetrics};

/// `SimpleColoredComponent`'s `ipad` (1, 2) and its empty 1 pixel border on every side.
const IPAD_Y: i32 = 1;
const BORDER: i32 = TEXT_BORDER as i32;

/// Where the text component goes in its owner of `owner` size (`getTextComponentBound`): its
/// origin and size, in whole pixels.
pub fn bounds(owner: Size<f32>, text_width: f32, font_height: i32, above_center: bool) -> (i32, i32, i32, i32) {
    let width = (IPAD_LEFT as i32 * 2 + BORDER * 2) + text_width.ceil() as i32;
    let height = IPAD_Y * 2 + BORDER * 2 + font_height;
    let x = (owner.width as i32 - width) / 2;
    let y = (owner.height as i32 - height) / if above_center { 3 } else { 2 };
    (x, y, width, height)
}

/// The status text in an owner of `owner` size, as an absolutely placed element.
pub fn status_text(text: SharedString, owner: Size<f32>, above_center: bool, window: &Window, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let font = crate::fonts::ui_font(&theme.ui_font_family);
    let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
    let text_width = f32::from(java_string_width(&text, &font, theme.ui_font_size, window));
    let (x, y, _, height) = bounds(owner, text_width, metrics.height, above_center);
    let baseline = metrics.colored_component_baseline(height);
    div()
        .absolute()
        .left(px(x as f32))
        .top(px(y as f32))
        .child(
            div()
                .absolute()
                .left(px(IPAD_LEFT + TEXT_BORDER))
                .top(metrics.top_for_baseline(baseline))
                .line_height(metrics.line_height())
                .whitespace_nowrap()
                .text_color(window_theme::info_foreground(theme))
                .child(text),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_a_third_of_the_way_down() {
        // A 268 by 155 tree with a 190 pixel text and a 17 pixel font: 196 by 21 at (36, 44).
        assert_eq!(bounds(gpui::size(268., 155.), 190., 17, true), (36, 44, 196, 21));
        assert_eq!(bounds(gpui::size(268., 155.), 190., 17, false).1, 67);
    }
}
