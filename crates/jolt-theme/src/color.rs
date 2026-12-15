// Copyright 2000-2024 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/util/src/com/intellij/ui/ColorHexUtil.java.

use std::fmt;

/// An sRGB color with straight (not premultiplied) alpha, as `java.awt.Color` stores it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(0xFF, 0xFF, 0xFF);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 0xFF }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// An opaque color from `0xRRGGBB`, like `new Color(int)`.
    pub const fn from_rgb(rgb: u32) -> Self {
        Self::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }

    /// Parses `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA`. The `#` may also be `0x` or absent.
    /// Port of `ColorHexUtil.fromHexOrNull`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text
            .strip_prefix('#')
            .or_else(|| text.strip_prefix("0x"))
            .unwrap_or(text)
            .as_bytes();
        let nibble = |i: usize| -> Option<u8> { (digits[i] as char).to_digit(16).map(|d| d as u8) };
        let one = |i: usize| nibble(i).map(|d| d * 17);
        let two = |i: usize| Some(nibble(i)? * 16 + nibble(i + 1)?);
        match digits.len() {
            3 => Some(Self::rgb(one(0)?, one(1)?, one(2)?)),
            4 => Some(Self::rgba(one(0)?, one(1)?, one(2)?, one(3)?)),
            6 => Some(Self::rgb(two(0)?, two(2)?, two(4)?)),
            8 => Some(Self::rgba(two(0)?, two(2)?, two(4)?, two(6)?)),
            _ => None,
        }
    }

    /// `RRGGBB` or `RRGGBBAA` in upper case, without a `#`.
    pub fn to_hex(self, with_alpha: bool) -> String {
        if with_alpha {
            format!("{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        } else {
            format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        }
    }

    /// The same color with its alpha replaced by `alpha` (0.0 to 1.0).
    pub fn with_alpha(self, alpha: f32) -> Self {
        Self { a: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8, ..self }
    }

    /// This color painted over `background` (source-over compositing).
    pub fn over(self, background: Color) -> Color {
        let fa = self.a as f32 / 255.0;
        let ba = background.a as f32 / 255.0;
        let out_a = fa + ba * (1.0 - fa);
        if out_a <= 0.0 {
            return Color::TRANSPARENT;
        }
        let mix = |f: u8, b: u8| -> u8 {
            ((f as f32 * fa + b as f32 * ba * (1.0 - fa)) / out_a).round() as u8
        };
        Color::rgba(
            mix(self.r, background.r),
            mix(self.g, background.g),
            mix(self.b, background.b),
            (out_a * 255.0).round() as u8,
        )
    }
}

impl fmt::Debug for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.to_hex(self.a != 0xFF))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_hex_forms() {
        assert_eq!(Color::from_hex("#FFF"), Some(Color::WHITE));
        assert_eq!(Color::from_hex("#0008"), Some(Color::rgba(0, 0, 0, 0x88)));
        assert_eq!(Color::from_hex("#3574F0"), Some(Color::rgb(0x35, 0x74, 0xF0)));
        assert_eq!(Color::from_hex("0x3574f0"), Some(Color::rgb(0x35, 0x74, 0xF0)));
        assert_eq!(Color::from_hex("#FFFFFF3B"), Some(Color::rgba(0xFF, 0xFF, 0xFF, 0x3B)));
        assert_eq!(Color::from_hex("#12345"), None);
        assert_eq!(Color::from_hex("#GGGGGG"), None);
    }

    #[test]
    fn composites_over_opaque_background() {
        let half_white = Color::rgba(0xFF, 0xFF, 0xFF, 0x80);
        let result = half_white.over(Color::BLACK);
        assert_eq!(result.a, 0xFF);
        assert_eq!(result.r, 0x80);
    }
}
