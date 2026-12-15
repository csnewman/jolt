//! Fonts bundled with Jolt. JetBrains Mono is IntelliJ's default editor font; it is licensed under
//! the SIL Open Font License 1.1 (see `fonts/jetbrains-mono/OFL.txt`).

use std::borrow::Cow;

use gpui::App;

/// The family name of the bundled editor font.
pub const EDITOR_FONT_FAMILY: &str = "JetBrains Mono";

const FONTS: &[&[u8]] = &[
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
