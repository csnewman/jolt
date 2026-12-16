//! Fonts bundled with Jolt, both licensed under the SIL Open Font License 1.1 (see the `OFL.txt` next
//! to each): Inter, the New UI's UI font, and JetBrains Mono, IntelliJ's default editor font.

use std::borrow::Cow;

use gpui::App;

/// The family name of the bundled UI font. The New UI uses Inter at 13 (`LafManagerImpl.useInterFont`).
pub const UI_FONT_FAMILY: &str = "Inter";

/// The family name of the bundled editor font.
pub const EDITOR_FONT_FAMILY: &str = "JetBrains Mono";

const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/inter/Inter-Regular.otf"),
    include_bytes!("../fonts/inter/Inter-Italic.otf"),
    include_bytes!("../fonts/inter/Inter-SemiBold.otf"),
    include_bytes!("../fonts/inter/Inter-SemiBoldItalic.otf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Thin.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ThinItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ExtraLight.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ExtraLightItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Light.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-LightItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Italic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Medium.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-MediumItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-SemiBold.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-SemiBoldItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Bold.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-BoldItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ExtraBold.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ExtraBoldItalic.ttf"),
];

/// The bundled editor font's files, by weight (100 to 800), not italic: their OpenType features
/// are read from them.
const EDITOR_FONT_WEIGHTS: &[(u16, &[u8])] = &[
    (100, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Thin.ttf")),
    (200, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ExtraLight.ttf")),
    (300, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Light.ttf")),
    (400, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Regular.ttf")),
    (500, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Medium.ttf")),
    (600, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-SemiBold.ttf")),
    (700, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Bold.ttf")),
    (800, include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-ExtraBold.ttf")),
];

/// The subfamilies of a bundled family that are not italic, with their weights, lightest first
/// (`FontFamilyService.getSubFamilies`); none for other families.
pub fn bundled_subfamilies(family: &str) -> Vec<(&'static str, u16)> {
    if family != EDITOR_FONT_FAMILY {
        return Vec::new();
    }
    const NAMES: [&str; 8] = ["Thin", "ExtraLight", "Light", "Regular", "Medium", "SemiBold", "Bold", "ExtraBold"];
    NAMES.iter().zip(EDITOR_FONT_WEIGHTS).map(|(name, (weight, _))| (*name, *weight)).collect()
}

/// The OpenType substitution features (`GSUB`) of a bundled family's regular font, by tag; none
/// for other families (`JBR.getFontExtensions().getAvailableFeatures`).
pub fn bundled_features(family: &str) -> Vec<String> {
    if family != EDITOR_FONT_FAMILY {
        return Vec::new();
    }
    EDITOR_FONT_WEIGHTS.iter().find(|(weight, _)| *weight == 400).map(|(_, data)| gsub_features(data)).unwrap_or_default()
}

/// The feature tags of a font's `GSUB` table (its FeatureList), each once.
pub fn gsub_features(font: &[u8]) -> Vec<String> {
    let u16_at = |offset: usize| font.get(offset..offset + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let u32_at = |offset: usize| font.get(offset..offset + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(tables) = u16_at(4) else { return Vec::new() };
    let gsub = (0..tables).find_map(|index| {
        let record = 12 + 16 * index;
        (font.get(record..record + 4) == Some(b"GSUB")).then(|| u32_at(record + 8)).flatten()
    });
    let Some(gsub) = gsub else { return Vec::new() };
    let Some(list) = u16_at(gsub + 6).map(|offset| gsub + offset) else { return Vec::new() };
    let count = u16_at(list).unwrap_or(0);
    let mut tags: Vec<String> = Vec::new();
    for index in 0..count {
        let record = list + 2 + 6 * index;
        if let Some(tag) = font.get(record..record + 4).and_then(|tag| std::str::from_utf8(tag).ok())
            && !tags.iter().any(|known| known == tag)
        {
            tags.push(tag.to_owned());
        }
    }
    tags
}

/// Registers the bundled fonts with gpui's text system.
pub fn load(cx: &App) {
    if let Err(error) = cx.text_system().add_fonts(FONTS.iter().map(|font| Cow::Borrowed(*font)).collect()) {
        log::error!("cannot load the bundled fonts: {error:#}");
    }
}

/// The OpenType features of UI text. Java2D lays out text without any (no kerning, ligatures or
/// contextual alternates) unless a font asks for them, and IntelliJ's UI fonts don't.
pub fn ui_font_features() -> gpui::FontFeatures {
    gpui::FontFeatures(std::sync::Arc::new(vec![("kern".into(), 0), ("liga".into(), 0), ("calt".into(), 0)]))
}

/// The UI font as a gpui font, with [`ui_font_features`].
pub fn ui_font(family: &gpui::SharedString) -> gpui::Font {
    gpui::Font { features: ui_font_features(), ..gpui::font(family.clone()) }
}

/// Whether text painters that set up their graphics through `UISettings.setupAntialiasing` (the
/// empty editor text among them) draw with fractional metrics: `getPreferredFractionalMetricsValue`
/// with the default settings, on from macOS Catalina, and elsewhere only with greyscale
/// antialiasing, where the IDE's text is antialiased subpixel by default.
pub fn painter_fractional_metrics() -> bool {
    cfg!(target_os = "macos")
}

/// The features of UI text drawn with fractional metrics: [`ui_font_features`]' own, listed in
/// another order, so that the text system tells this text apart and keeps its exact advances
/// (`integer_metrics`).
pub fn fractional_ui_font_features() -> gpui::FontFeatures {
    gpui::FontFeatures(std::sync::Arc::new(vec![("calt".into(), 0), ("liga".into(), 0), ("kern".into(), 0)]))
}

/// The feature that marks a font's text as drawn into an image: a stylistic set left off, as it is
/// anyway, so the glyphs don't change but the font gets an id of its own (gpui keys fonts by their
/// features), which the text system rasterizes as an image's text (see `integer_metrics`).
const IMAGE_TEXT_MARK: &str = "ss20";

/// `font` for text Java2D draws into an image (a `BufferedImage`) rather than on screen, as the
/// icons it generates from text: CoreGraphics smooths text only on screen (font smoothing, which
/// thickens the glyphs), so an image's text is thinner.
pub fn image_text_font(font: gpui::Font) -> gpui::Font {
    let mut features = (*font.features.0).clone();
    features.push((IMAGE_TEXT_MARK.into(), 0));
    gpui::Font { features: gpui::FontFeatures(std::sync::Arc::new(features)), ..font }
}

/// Whether [`image_text_font`] marked the features, and the features without the mark.
pub(crate) fn image_text_mark(features: &gpui::FontFeatures) -> (bool, gpui::FontFeatures) {
    match features.0.last() {
        Some((tag, 0)) if tag == IMAGE_TEXT_MARK => {
            let unmarked = features.0[..features.0.len() - 1].to_vec();
            (true, gpui::FontFeatures(std::sync::Arc::new(unmarked)))
        }
        _ => (false, features.clone()),
    }
}

/// The UI font laid out with fractional metrics, as `GraphicsUtil.fontMetrics` measures it.
pub fn fractional_ui_font(family: &gpui::SharedString) -> gpui::Font {
    gpui::Font { features: fractional_ui_font_features(), ..gpui::font(family.clone()) }
}

/// The UI font of a painter that sets up its graphics through `UISettings.setupAntialiasing`: laid
/// out with fractional metrics where [`painter_fractional_metrics`] says so.
pub fn painter_font(family: &gpui::SharedString) -> gpui::Font {
    if painter_fractional_metrics() { fractional_ui_font(family) } else { ui_font(family) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_editor_fonts_features() {
        let features = bundled_features(EDITOR_FONT_FAMILY);
        for tag in ["zero", "ss01", "ss20", "cv01", "cv99", "calt"] {
            assert!(features.iter().any(|feature| feature == tag), "{tag} missing from {features:?}");
        }
        assert!(bundled_features("Menlo").is_empty());
    }

    #[test]
    fn lists_the_editor_fonts_weights() {
        let weights: Vec<u16> = bundled_subfamilies(EDITOR_FONT_FAMILY).iter().map(|(_, weight)| *weight).collect();
        assert_eq!(weights, [100, 200, 300, 400, 500, 600, 700, 800]);
    }
}
