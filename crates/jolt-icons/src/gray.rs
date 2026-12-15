// Copyright 2000-2023 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/util/ui/src/com/intellij/util/ui/GrayFilter.java.

//! The filter that turns icons gray for their disabled look.

use jolt_theme::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrayFilter {
    brightness: f32,
    contrast: f32,
    alpha: i32,
}

impl GrayFilter {
    /// `brightness` and `contrast` in -100..=100 (0 has no effect), `alpha` in 0..=100 (100 has no
    /// effect).
    pub fn new(brightness: i32, contrast: i32, alpha: i32) -> Self {
        let brightness = brightness.clamp(-100, 100);
        Self {
            // Cubic in 0..100.
            brightness: (brightness as f32).powi(3) / (100. * 100.),
            contrast: contrast.clamp(-100, 100) as f32 / 100.,
            alpha: alpha.clamp(0, 100),
        }
    }

    /// Parses a theme value such as `-70,-70,100`.
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(',').map(|part| part.trim().parse::<i32>());
        Some(Self::new(parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?))
    }

    /// Port of `filterRGB`: NTSC gray, then brightness, then contrast; alpha scaled.
    pub fn filter(&self, color: Color) -> Color {
        let mut gray = (0.30 * color.r as f64 + 0.59 * color.g as f64 + 0.11 * color.b as f64) as i32;
        let brightness = self.brightness as f64;
        gray = if brightness >= 0. {
            ((gray as f64 + brightness * 255.) / (1. + brightness)) as i32
        } else {
            (gray as f64 / (1. - brightness)) as i32
        };
        let contrast = self.contrast as f64;
        gray = if contrast >= 0. {
            if gray >= 127 {
                (gray as f64 + (255 - gray) as f64 * contrast) as i32
            } else {
                (gray as f64 - gray as f64 * contrast) as i32
            }
        } else {
            (127. + (gray - 127) as f64 * (contrast + 1.)) as i32
        };
        let gray = gray.clamp(0, 255) as u8;
        let alpha = (color.a as i32 * self.alpha / 100) as u8;
        Color::rgba(gray, gray, gray, alpha)
    }
}

impl Default for GrayFilter {
    /// `UIUtil.getGrayFilter`'s fallback.
    fn default() -> Self {
        Self::new(33, -35, 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_theme_filter_dims_colors() {
        let filter = GrayFilter::parse("-70,-70,100").unwrap();
        let gray = filter.filter(Color::from_rgb(0xCED0D6));
        assert_eq!(gray.r, gray.g);
        assert!(gray.r < 0xCE, "{gray:?}");
        assert_eq!(gray.a, 0xFF);
    }
}
