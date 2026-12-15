//! gpui building blocks in IntelliJ's design language.
//!
//! [`Theme`] is the active theme as a gpui global, [`current_theme`] reads the values each part of
//! the UI needs (the equivalent of `JBUI.CurrentTheme`), and the components draw with them.

mod action_button;
pub mod current_theme;
pub mod fonts;
mod icon;
mod theme;

pub use action_button::ActionButton;
pub use icon::{Icon, icon};
pub use jolt_icons::expui as icons;
pub use theme::{ActiveTheme, Theme, edges, hsla};

use gpui::{App, Hsla, IntoElement, Styled, div};

/// Loads the bundled fonts and makes `theme_id` the active theme. Call once at startup.
pub fn init(theme_id: &str, cx: &mut App) -> Result<(), jolt_theme::ThemeError> {
    fonts::load(cx);
    Theme::set(theme_id, cx)
}

/// A one pixel line, `vertical` or horizontal.
pub fn separator(color: Hsla, vertical: bool) -> impl IntoElement {
    let line = div().flex_none().bg(color);
    if vertical { line.w(gpui::px(1.)).h_full() } else { line.h(gpui::px(1.)).w_full() }
}
