// Copyright 2000-2024 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ide/ui/UiThemePaletteCheckBoxScope.kt.

//! The New UI themes' check box colors (`NewThemeCheckboxPatcher`): every painted element of a
//! check box icon has an id naming its palette keys, `fill_stroke` or one key for both, and the
//! theme's `ColorPalette` gives those keys colors.

use std::borrow::Cow;
use std::collections::HashMap;

use jolt_theme::Color;

/// The palette keys a theme may set (`UiThemePaletteCheckBoxScope.paletteNames`).
pub const PALETTE_NAMES: &[&str] = &[
    "Checkbox.Background.Default",
    "Checkbox.Border.Default",
    "Checkbox.Foreground.Selected",
    "Checkbox.Background.Selected",
    "Checkbox.Border.Selected",
    "Checkbox.Focus.Wide",
    "Checkbox.Foreground.Disabled",
    "Checkbox.Background.Disabled",
    "Checkbox.Border.Disabled",
];

/// Whether an icon path is in the check box scope: the theme's check box and radio button icons.
pub fn in_scope(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with("checkBox") || name.starts_with("radio")
}

/// Returns `svg` with the fill and stroke of each element whose id names palette keys set to
/// those keys' colors.
pub fn patch_ids<'a>(svg: &'a [u8], palette: &HashMap<String, Color>) -> Cow<'a, [u8]> {
    if palette.is_empty() {
        return Cow::Borrowed(svg);
    }
    let Ok(text) = std::str::from_utf8(svg) else { return Cow::Borrowed(svg) };
    let mut out = String::with_capacity(text.len() + 32);
    let mut rest = text;
    let mut changed = false;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start..].find('>') else { break };
        let tag = &rest[start..start + len + 1];
        out.push_str(&rest[..start]);
        match attribute(tag, "id") {
            Some(id) => {
                let (fill_key, stroke_key) = id.split_once('_').unwrap_or((id, id));
                let mut patched = tag.to_owned();
                for (name, key) in [("fill", fill_key), ("stroke", stroke_key)] {
                    if let Some(color) = palette.get(key)
                        && let Some(value) = attribute(&patched, name)
                    {
                        let old = format!(" {name}=\"{value}\"");
                        let mut new = format!(" {name}=\"#{}\"", color.to_hex(false));
                        if color.a != 0xFF {
                            new.push_str(&format!(" {name}-opacity=\"{:.3}\"", color.a as f32 / 255.0));
                        }
                        patched = patched.replacen(&old, &new, 1);
                        changed = true;
                    }
                }
                out.push_str(&patched);
            }
            None => out.push_str(tag),
        }
        rest = &rest[start + len + 1..];
    }
    if !changed {
        return Cow::Borrowed(svg);
    }
    out.push_str(rest);
    Cow::Owned(out.into_bytes())
}

/// An attribute's value in a tag (` name="value"`).
fn attribute<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_fill_and_stroke_by_id() {
        let svg =
            br##"<svg><rect id="Checkbox.Background.Default_Checkbox.Border.Default" x="4.5" fill="#2B2D30" stroke="#5A5D63"/></svg>"##;
        let palette = HashMap::from([
            ("Checkbox.Background.Default".to_owned(), Color::from_hex("#FFFFFF").unwrap()),
            ("Checkbox.Border.Default".to_owned(), Color::from_hex("#A8ADBD").unwrap()),
        ]);
        let out = patch_ids(svg, &palette);
        let out = std::str::from_utf8(&out).unwrap();
        assert!(out.contains(r##"fill="#ffffff""##) || out.contains(r##"fill="#FFFFFF""##), "{out}");
        assert!(out.to_lowercase().contains(r##"stroke="#a8adbd""##), "{out}");
    }
}
