//! Fonts bundled with Jolt, both licensed under the SIL Open Font License 1.1 (see the `OFL.txt` next
//! to each): Inter, the New UI's UI font, and JetBrains Mono, IntelliJ's default editor font.

use std::borrow::Cow;

use gpui::App;

/// The family name of the bundled UI font. The New UI uses Inter at 13 (`LafManagerImpl.useInterFont`).
pub const UI_FONT_FAMILY: &str = "Inter";

/// The family name of the bundled editor font.
pub const EDITOR_FONT_FAMILY: &str = "JetBrains Mono";

const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/inter/Inter-Regular.ttf"),
    include_bytes!("../fonts/inter/Inter-Italic.ttf"),
    include_bytes!("../fonts/inter/Inter-Medium.ttf"),
    include_bytes!("../fonts/inter/Inter-SemiBold.ttf"),
    include_bytes!("../fonts/inter/Inter-Bold.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Italic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Bold.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-BoldItalic.ttf"),
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-SemiBold.ttf"),
];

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
