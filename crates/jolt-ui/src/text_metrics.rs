// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-api/src/com/intellij/ui/SimpleColoredComponent.java (getTextBaseLine)
// - platform/util/ui/src/com/intellij/util/ui/UIUtil.java (getStringY)

//! Where Swing puts text. IntelliJ lays text out with Java's integer font metrics and places
//! baselines with a few fixed formulas; these reproduce them so gpui text lands on the same pixels.

use gpui::{App, FontWeight, Pixels, SharedString, px};

/// A font's metrics in whole pixels, rounded as Java's font metrics round them: a value is rounded
/// up once its fraction reaches 0.05 (`(int) (value + 0.95)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub ascent: i32,
    pub descent: i32,
    pub leading: i32,
    /// `FontMetrics.getHeight()`: ascent + descent + leading.
    pub height: i32,
    exact_ascent: f32,
    exact_descent: f32,
}

impl FontMetrics {
    pub fn new(family: &SharedString, size: Pixels, weight: FontWeight, cx: &App) -> Self {
        let font = gpui::Font { weight, ..gpui::font(family.clone()) };
        let text_system = cx.text_system();
        let id = text_system.resolve_font(&font);
        let ascent = f32::from(text_system.ascent(id, size)).abs();
        let descent = f32::from(text_system.descent(id, size)).abs();
        // gpui does not expose the line gap; the bundled fonts (Inter, JetBrains Mono) have none.
        Self::from_exact(ascent, descent, 0.)
    }

    fn from_exact(ascent: f32, descent: f32, leading: f32) -> Self {
        let round = |value: f32| (value + 0.95) as i32;
        let rounded_ascent = round(ascent);
        let rounded_descent = round(descent);
        let leading_int = round(descent + leading) - rounded_descent;
        Self {
            ascent: rounded_ascent,
            descent: rounded_descent,
            leading: leading_int,
            height: rounded_ascent + rounded_descent + leading_int,
            exact_ascent: ascent,
            exact_descent: descent,
        }
    }

    /// The ascent before rounding, which puts the baseline that far into a line placed with
    /// [`Self::top_for_baseline`].
    pub fn exact_ascent(&self) -> f32 {
        self.exact_ascent
    }

    /// `EffectPainter2D.paintUnderline` for `LINE_UNDERSCORE` with `ide.text.effect.new.metrics`:
    /// the line's offset below the baseline and its thickness, from the font's underline at
    /// `size` ([`crate::fonts::underline_metrics`]), at least a pixel each, the offset kept inside
    /// the descent, both rounded down.
    pub fn underline(&self, family: &str, size: Pixels, weight: FontWeight) -> (f32, f32) {
        let size = f32::from(size);
        let (offset, thickness) = crate::fonts::underline_metrics(family, weight).map_or((1., 1.), |(o, t)| (o * size, t * size));
        let thickness = thickness.floor().max(1.);
        let offset = offset.max(1.).min(self.descent as f32 - thickness);
        let offset = if offset < 1. { if self.descent > 3 { 1. } else { 0. } } else { offset.floor() };
        (offset, thickness)
    }

    /// The baseline of a `JLabel`'s text centered in a view `height` tall from `y`: Swing's
    /// `layoutCompoundLabel` halves the view and the text heights each as an integer, so an odd
    /// leftover pixel goes above the text, not below it as plain centering would put it.
    pub fn label_baseline(&self, y: i32, height: i32) -> i32 {
        y + height / 2 - self.height / 2 + self.ascent
    }

    /// `SimpleColoredComponent.getTextBaseLine` on the JetBrains Runtime: the baseline of text in a
    /// component `height` tall (trees, lists, tabs, breadcrumbs).
    pub fn colored_component_baseline(&self, height: i32) -> i32 {
        (height - self.height + 1).div_euclid(2) + self.ascent + self.leading
    }

    /// `UIUtil.getStringY`, plus the leading `TextPanel` adds on the JetBrains Runtime: the
    /// baseline of text centered by its logical bounds in a component `height` tall.
    pub fn string_y(&self, height: i32) -> i32 {
        let center = (height / 2) as f32;
        let bounds_height = self.exact_ascent + self.exact_descent;
        (center - bounds_height / 2. + self.exact_ascent) as i32 + self.leading
    }

    /// The line height to give gpui text placed with [`Self::top_for_baseline`].
    pub fn line_height(&self) -> Pixels {
        px(self.exact_ascent + self.exact_descent)
    }

    /// The top of a gpui text line of [`Self::line_height`] whose baseline is at `baseline`.
    /// gpui puts the baseline at `top + (line_height - ascent - descent) / 2 + ascent`.
    pub fn top_for_baseline(&self, baseline: i32) -> Pixels {
        px(baseline as f32 - self.exact_ascent)
    }
}

/// `FontMetrics.stringWidth` with the integer text metrics IntelliJ's UI uses
/// (`FRACTIONALMETRICS_OFF`): each glyph's advance rounded to whole pixels, then summed. Inter's
/// "9888 results" at 13 is 8+8+8+8+4+5+8+7+8+3+5+7 = 79, where its exact advances sum to 77.6.
pub fn java_string_width(text: &str, font: &gpui::Font, size: Pixels, window: &gpui::Window) -> Pixels {
    let text_system = window.text_system();
    let id = text_system.resolve_font(font);
    px(text
        .chars()
        .map(|ch| text_system.advance(id, size, ch).map_or(0., |advance| (f32::from(advance.width) + 0.5).floor()))
        .sum())
}

/// `GlyphVector.getPixelBounds` with integer metrics: the text's ink, each glyph where the rounded
/// advances before it end, rounded out to whole pixels; y down from the baseline. None for text
/// without ink.
pub fn pixel_bounds(text: &str, font: &gpui::Font, size: Pixels, window: &gpui::Window) -> Option<gpui::Bounds<f32>> {
    let text_system = window.text_system();
    let id = text_system.resolve_font(font);
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut x = 0.;
    for ch in text.chars() {
        // The glyph's box in font units scaled to the size, y up from the baseline.
        if let Ok(glyph) = text_system.typographic_bounds(id, size, ch)
            && glyph.size.width > px(0.)
            && glyph.size.height > px(0.)
        {
            let (gx, gy) = (f32::from(glyph.origin.x), f32::from(glyph.origin.y));
            left = left.min(x + gx);
            right = right.max(x + gx + f32::from(glyph.size.width));
            top = top.min(-(gy + f32::from(glyph.size.height)));
            bottom = bottom.max(-gy);
        }
        x += text_system.advance(id, size, ch).map_or(0., |advance| (f32::from(advance.width) + 0.5).floor());
    }
    (left <= right).then(|| {
        let (left, top) = (left.floor(), top.floor());
        gpui::Bounds::new(gpui::point(left, top), gpui::size(right.ceil() - left, bottom.ceil() - top))
    })
}

/// Text clipped as Swing's `layoutCompoundLabel` shows text too wide for its label (which the
/// editor's placeholder uses): text wider than `available` keeps the characters that fit once
/// room for "..." is taken, then the "...".
pub fn clip_string(text: &str, available: f32, font: &gpui::Font, size: Pixels, window: &gpui::Window) -> String {
    const CLIP: &str = "...";
    let width = |text: &str| f32::from(java_string_width(text, font, size, window));
    if width(text) <= available {
        return text.to_owned();
    }
    let room = available - width(CLIP);
    if room <= 0. {
        return CLIP.to_owned();
    }
    let mut used = 0.;
    let mut end = text.len();
    for (index, ch) in text.char_indices() {
        used += width(ch.encode_utf8(&mut [0; 4]));
        if used > room {
            end = index;
            break;
        }
    }
    format!("{}{CLIP}", &text[..end])
}

/// `FontMetrics.stringWidth` with fractional metrics: the advance sum rounded to the nearest pixel.
pub fn string_width(advance: Pixels) -> Pixels {
    px((f32::from(advance) + 0.5).floor())
}

/// `FontMetrics.stringWidth` in a painter that sets up its graphics through
/// `UISettings.setupAntialiasing`, whose font is [`crate::fonts::painter_font`]: with fractional
/// metrics where that painter has them, with integer ones elsewhere.
pub fn painter_string_width(text: &str, font: &gpui::Font, size: Pixels, window: &gpui::Window) -> Pixels {
    if !crate::fonts::painter_fractional_metrics() {
        return java_string_width(text, font, size, window);
    }
    fractional_string_width(text, font, size, window)
}

/// `FontMetrics.stringWidth` with fractional metrics (`GraphicsUtil.fontMetrics`), for a font laid
/// out with them (`fonts::fractional_ui_font`): the exact advances' sum, rounded.
pub fn fractional_string_width(text: &str, font: &gpui::Font, size: Pixels, window: &gpui::Window) -> Pixels {
    let run = gpui::TextRun {
        len: text.len(),
        font: font.clone(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    string_width(window.text_system().shape_line(text.to_string().into(), size, &[run], None).width)
}

#[cfg(test)]
// Inter's descent at 13 pixels is 3.14, not an approximation of pi.
#[allow(clippy::approx_constant)]
mod tests {
    use super::*;

    #[test]
    fn rounds_like_java() {
        // Inter at 13: ascent 12.59, descent 3.14.
        let metrics = FontMetrics::from_exact(12.59, 3.14, 0.);
        assert_eq!((metrics.ascent, metrics.descent, metrics.height), (13, 4, 17));
        let metrics = FontMetrics::from_exact(12.04, 3.04, 0.);
        assert_eq!((metrics.ascent, metrics.descent), (12, 3));
    }

    #[test]
    fn baselines() {
        let metrics = FontMetrics::from_exact(12.59, 3.14, 0.);
        // (24 - 17 + 1) / 2 + 13
        assert_eq!(metrics.colored_component_baseline(24), 17);
        // 29 / 2 = 14; 14 - 7.865 + 12.59 = 18.7
        assert_eq!(metrics.string_y(29), 18);
    }
}
