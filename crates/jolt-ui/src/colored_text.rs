// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-api/src/com/intellij/ui/SimpleColoredComponent.java.

//! Text in fragments of their own weight and color, with an icon before them, as
//! `SimpleColoredComponent` (and so `ColoredTreeCellRenderer` and `ColoredListCellRenderer`)
//! paints it: the icon after the left `ipad`, the text after the icon-text gap and a private
//! 1 pixel border, each fragment where the one before ends by its width with integer metrics, the
//! text on the component's baseline.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};

use crate::text_metrics::java_string_width;
use crate::{ActiveTheme, FontMetrics, icon};

/// `myIpad`'s left inset (`JBInsets.create(1, 2)`).
pub const IPAD_LEFT: f32 = 2.;
/// `myIconTextGap`.
pub const ICON_TEXT_GAP: f32 = 2.;
/// The empty border `SimpleColoredComponent` keeps before its text.
pub const TEXT_BORDER: f32 = 1.;
/// The icons a renderer shows.
pub const ICON_SIZE: f32 = 16.;

/// A run of text and how it is drawn (`SimpleTextAttributes`).
#[derive(Clone, Debug)]
pub struct Fragment {
    pub text: SharedString,
    pub weight: FontWeight,
    pub color: Hsla,
    /// `STYLE_UNDERLINE`, as a link's text has it.
    pub underline: bool,
}

impl Fragment {
    pub fn new(text: impl Into<SharedString>, color: Hsla) -> Self {
        Self { text: text.into(), weight: FontWeight::NORMAL, color, underline: false }
    }

    pub fn bold(text: impl Into<SharedString>, color: Hsla) -> Self {
        Self { text: text.into(), weight: FontWeight::SEMIBOLD, color, underline: false }
    }

    pub fn underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }
}

/// Fragments side by side from the left of a relative element: each where the one before ends,
/// by its width with integer metrics (`SimpleColoredComponent.doPaintText`). Empty fragments take
/// no room.
pub fn fragments(texts: impl IntoIterator<Item = Fragment>, window: &Window, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let base = crate::fonts::ui_font(&theme.ui_font_family);
    let mut x = 0.;
    let mut row = div().relative().h_full();
    for fragment in texts.into_iter().filter(|fragment| !fragment.text.is_empty()) {
        let font = gpui::Font { weight: fragment.weight, ..base.clone() };
        let width = f32::from(java_string_width(&fragment.text, &font, theme.ui_font_size, window));
        // `SimpleColoredComponent.doPaintText`: an underline below the baseline, which the
        // caller puts the ascent into the line (`EffectPainter2D.LINE_UNDERSCORE`).
        let underline = fragment.underline.then(|| {
            let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, fragment.weight, cx);
            let (offset, thickness) = metrics.underline(&theme.ui_font_family, theme.ui_font_size, fragment.weight);
            let baseline = metrics.exact_ascent();
            div().absolute().left(px(x)).top(px(baseline + offset)).w(px(width)).h(px(thickness)).bg(fragment.color)
        });
        row = row
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(x))
                    .whitespace_nowrap()
                    .font_weight(fragment.weight)
                    .text_color(fragment.color)
                    .child(fragment.text),
            )
            .children(underline);
        x += width;
    }
    row
}

/// The width the fragments take.
pub fn fragments_width(texts: &[Fragment], window: &Window, cx: &App) -> f32 {
    let theme = cx.theme();
    let base = crate::fonts::ui_font(&theme.ui_font_family);
    texts
        .iter()
        .map(|fragment| {
            let font = gpui::Font { weight: fragment.weight, ..base.clone() };
            f32::from(java_string_width(&fragment.text, &font, theme.ui_font_size, window))
        })
        .sum()
}

/// A `SimpleColoredComponent` filling its parent: an optional icon and the fragments, laid out for
/// a component of `height` (a tree's or list's row).
#[derive(IntoElement)]
pub struct ColoredCell {
    icon: Option<SharedString>,
    fragments: Vec<Fragment>,
    height: f32,
    /// `myIpad`'s left and right insets.
    ipad: (f32, f32),
}

impl ColoredCell {
    pub fn new(height: f32) -> Self {
        Self { icon: None, fragments: Vec::new(), height, ipad: (IPAD_LEFT, IPAD_LEFT) }
    }

    /// `setIpad`: the room at the left and the right.
    pub fn ipad(mut self, left: f32, right: f32) -> Self {
        self.ipad = (left, right);
        self
    }

    pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// `append`: a fragment of text.
    pub fn append(mut self, fragment: Fragment) -> Self {
        self.fragments.push(fragment);
        self
    }

    pub fn append_all(mut self, fragments: impl IntoIterator<Item = Fragment>) -> Self {
        self.fragments.extend(fragments);
        self
    }

    /// Where the text starts in the cell.
    pub fn text_x(has_icon: bool) -> f32 {
        Self::text_x_after(IPAD_LEFT, has_icon)
    }

    fn text_x_after(ipad: f32, has_icon: bool) -> f32 {
        ipad + if has_icon { ICON_SIZE + ICON_TEXT_GAP } else { 0. } + TEXT_BORDER
    }

    /// The cell's preferred width (`SimpleColoredComponent.computePreferredSize`): the ipad, the
    /// icon and its gap, the text inside its border, and the ipad again.
    pub fn preferred_width(&self, window: &Window, cx: &App) -> f32 {
        Self::text_x_after(self.ipad.0, self.icon.is_some()) + fragments_width(&self.fragments, window, cx) + TEXT_BORDER + self.ipad.1
    }
}

impl RenderOnce for ColoredCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(self.height as i32);
        let text_x = Self::text_x_after(self.ipad.0, self.icon.is_some());
        let icon_y = ((self.height as i32 - ICON_SIZE as i32) / 2) as f32;
        div()
            .relative()
            .size_full()
            .when_some(self.icon, |cell, path| cell.child(div().absolute().left(px(self.ipad.0)).top(px(icon_y)).child(icon(path))))
            .child(
                fragments(self.fragments, window, cx)
                    .absolute()
                    .left(px(text_x))
                    .top(metrics.top_for_baseline(baseline))
                    .line_height(metrics.line_height()),
            )
    }
}
