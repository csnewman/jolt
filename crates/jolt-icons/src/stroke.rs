// Copyright 2000-2023 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/util/ui/src/com/intellij/ui/icons/stroke.kt.

//! Stroke icons (`toStrokeIcon`): an icon drawn as outlines in one color, used where an icon sits on
//! a colored background or must take a widget's color, such as a selected tool window button or
//! the run widget's buttons.

use std::borrow::Cow;

use jolt_theme::Color;

use crate::patch::map_colors;

/// Stroke colors of New UI icons, light and dark, replaced by the result color.
const STROKE_COLORS: &[&str] = &[
    "black", "#000000", "white", "#ffffff", "#818594", "#6c707e", "#3574f0", "#5fb865", "#e35252", "#eb7171",
    "#e3ae4d", "#fcc75b", "#f28c35", "#955ae0", "#a8adbd", "#ced0d6",
];

/// Fill colors of light icons, removed.
const BACKGROUND_COLORS: &[&str] =
    &["#ebecf0", "#e7effd", "#dff2e0", "#f2fcf3", "#ffe8e8", "#fff5f5", "#fff8e3", "#fff4eb", "#eee0ff"];

/// The stroke version of the icon at `path` in `color`: its hand-authored `_stroke` variant with
/// its white placeholder strokes recolored, or else the icon itself with its stroke colors
/// recolored and its background fills removed.
pub fn stroke_icon(path: &str, color: Color) -> Option<Cow<'static, [u8]>> {
    if let Some(stem) = path.strip_suffix(".svg")
        && let Some(svg) = crate::load(&format!("{stem}_stroke.svg"), false)
    {
        let white = [Color::WHITE];
        return Some(recolor(svg, &white, &[], color));
    }
    // `replaceCachedImageIcon`: the light icon, whose colors the lists name (`isDark = false`).
    let svg = crate::load(path, false)?;
    let strokes: Vec<Color> = STROKE_COLORS.iter().filter_map(|c| parse(c)).collect();
    let backgrounds: Vec<Color> = BACKGROUND_COLORS.iter().filter_map(|c| parse(c)).collect();
    Some(recolor(svg, &strokes, &backgrounds, color))
}

fn recolor(svg: Cow<'static, [u8]>, strokes: &[Color], backgrounds: &[Color], color: Color) -> Cow<'static, [u8]> {
    let same = |a: Color, b: Color| a.r == b.r && a.g == b.g && a.b == b.b;
    let patched = map_colors(&svg, |c| {
        if strokes.iter().any(|s| same(*s, c)) {
            Some(color)
        } else if backgrounds.iter().any(|b| same(*b, c)) {
            Some(Color::TRANSPARENT)
        } else {
            None
        }
    });
    Cow::Owned(patched.into_owned())
}

pub(crate) fn parse(value: &str) -> Option<Color> {
    match value {
        "white" => Some(Color::WHITE),
        "black" => Some(Color::BLACK),
        hex if hex.starts_with('#') => Color::from_hex(hex),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_authored_stroke_variant() {
        let svg = stroke_icon(crate::expui::run::RUN, Color::from_rgb(0x57965C)).unwrap();
        let text = std::str::from_utf8(&svg).unwrap();
        assert!(text.contains(r##"stroke="#57965C""##), "{text}");
    }

    #[test]
    fn recolors_strokes_without_a_variant() {
        let svg = stroke_icon(crate::expui::toolwindows::PROJECT, Color::WHITE).unwrap();
        let text = std::str::from_utf8(&svg).unwrap();
        assert!(text.contains(r##"stroke="#FFFFFF""##), "{text}");
    }
}
