//! UI text laid out the way Java2D lays it out with integer font metrics (`FRACTIONALMETRICS_OFF`,
//! which IntelliJ's UI uses): each glyph advances by its advance rounded to whole pixels, so
//! Inter's "9888 results" at 13 is 79 pixels wide where its exact advances sum to 77.6. gpui places
//! glyphs at their exact advances, leaving long UI strings several pixels narrower than IntelliJ's.
//!
//! [`IntegerMetricsTextSystem`] wraps the platform's text system and moves the glyphs of UI text,
//! the fonts requested with [`ui_font_features`], onto whole-pixel advances, fallback glyphs in
//! that text included. Other text, the editor's, keeps its exact layout.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use anyhow::Result;
use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout, MissingGlyphSink, Pixels,
    PlatformTextSystem, RenderGlyphParams, ShapedGlyphs, Size, TextRenderingMode, px,
};

use crate::fonts::ui_font_features;

pub struct IntegerMetricsTextSystem {
    inner: Arc<dyn PlatformTextSystem>,
    /// The fonts of UI text, laid out with whole-pixel advances.
    ui_fonts: RwLock<HashSet<FontId>>,
    units_per_em: RwLock<HashMap<FontId, f32>>,
}

impl IntegerMetricsTextSystem {
    pub fn new(inner: Arc<dyn PlatformTextSystem>) -> Self {
        Self { inner, ui_fonts: RwLock::default(), units_per_em: RwLock::default() }
    }

    fn units_per_em(&self, font_id: FontId) -> f32 {
        if let Some(units) = self.units_per_em.read().unwrap().get(&font_id) {
            return *units;
        }
        let units = self.inner.font_metrics(font_id).units_per_em as f32;
        self.units_per_em.write().unwrap().insert(font_id, units);
        units
    }

    /// A glyph's advance rounded to whole pixels, as `FontMetrics.charWidth` gives it.
    fn integer_advance(&self, font_id: FontId, glyph_id: GlyphId, font_size: Pixels) -> f32 {
        let advance = self.inner.advance(font_id, glyph_id).map_or(0., |advance| advance.width);
        (advance / self.units_per_em(font_id) * f32::from(font_size) + 0.5).floor()
    }
}

impl PlatformTextSystem for IntegerMetricsTextSystem {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.inner.add_fonts(fonts)
    }

    fn set_missing_glyph_sink(&self, sink: Option<Arc<dyn MissingGlyphSink>>) {
        self.inner.set_missing_glyph_sink(sink)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.inner.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> Result<FontId> {
        let id = self.inner.font_id(descriptor)?;
        if descriptor.features == ui_font_features() {
            self.ui_fonts.write().unwrap().insert(id);
        }
        Ok(id)
    }

    fn prewarm_fonts(&self, font_ids: &[FontId]) {
        self.inner.prewarm_fonts(font_ids)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.inner.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Bounds<f32>> {
        self.inner.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Size<f32>> {
        self.inner.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.inner.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        self.inner.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.inner.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let layout = self.inner.layout_line(text, font_size, runs);
        // The text's byte ranges that are UI text, by the fonts their runs asked for.
        let ui_ranges: Vec<(usize, usize)> = {
            let ui_fonts = self.ui_fonts.read().unwrap();
            let mut start = 0;
            let mut ranges = Vec::new();
            for run in runs {
                if ui_fonts.contains(&run.font_id) {
                    ranges.push((start, start + run.len));
                }
                start += run.len;
            }
            ranges
        };
        if ui_ranges.is_empty() {
            return layout;
        }
        whole_pixel_advances(layout, &ui_ranges, |font_id, glyph_id| self.integer_advance(font_id, glyph_id, font_size))
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.inner.recommended_rendering_mode(font_id, font_size)
    }

    fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
        self.inner.glyph_dilation_for_color(color)
    }
}

/// Moves the glyphs of `layout` that come from the UI text in `ui_ranges` onto whole-pixel
/// advances; any other glyph keeps the advance it had. The line's width follows.
fn whole_pixel_advances(
    mut layout: LineLayout,
    ui_ranges: &[(usize, usize)],
    integer_advance: impl Fn(FontId, GlyphId) -> f32,
) -> LineLayout {
    let is_ui = |index: usize| ui_ranges.iter().any(|&(start, end)| (start..end).contains(&index));
    // The exact positions, in paint order, to keep the advances of the glyphs left as they are.
    let exact: Vec<f32> =
        layout.runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| f32::from(glyph.position.x))).collect();
    let mut x = 0.;
    let mut k = 0;
    for run in &mut layout.runs {
        let mut glyphs = std::mem::take(&mut run.glyphs).into_vec();
        for glyph in &mut glyphs {
            let advance = if is_ui(glyph.index) {
                integer_advance(run.font_id, glyph.id)
            } else {
                exact.get(k + 1).copied().unwrap_or(f32::from(layout.width)) - exact[k]
            };
            glyph.position.x = px(x);
            x += advance;
            k += 1;
        }
        run.glyphs = ShapedGlyphs::from_vec(glyphs);
    }
    layout.width = px(x);
    layout
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Point, ShapedGlyph, ShapedRun};

    fn glyph(id: u32, index: usize, x: f32) -> ShapedGlyph {
        ShapedGlyph { id: GlyphId(id), position: Point { x: px(x), y: px(0.) }, index, is_emoji: false }
    }

    #[test]
    fn rounds_ui_glyphs_and_keeps_the_rest() {
        let layout = LineLayout {
            font_size: px(13.),
            width: px(30.4),
            ascent: px(10.),
            descent: px(3.),
            runs: vec![
                ShapedRun {
                    font_id: FontId(0),
                    glyphs: ShapedGlyphs::from_vec(vec![glyph(1, 0, 0.), glyph(2, 1, 7.6), glyph(3, 2, 15.2)]),
                },
                ShapedRun { font_id: FontId(1), glyphs: ShapedGlyphs::from_vec(vec![glyph(4, 3, 22.8)]) },
            ],
            len: 4,
        };
        // Every glyph advances 7.6 pixels exactly; the UI ones, the first three, by 8.
        let layout = whole_pixel_advances(layout, &[(0, 3)], |_, _| 8.);
        let xs: Vec<f32> = layout.runs.iter().flat_map(|run| run.glyphs.iter().map(|g| f32::from(g.position.x))).collect();
        assert_eq!(xs, vec![0., 8., 16., 24.]);
        assert!((f32::from(layout.width) - 31.6).abs() < 0.001);
    }
}
