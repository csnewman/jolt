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
