//! gpui building blocks in IntelliJ's design language.
//!
//! [`Theme`] is the active theme as a gpui global, [`current_theme`] reads the values each part of
//! the UI needs (the equivalent of `JBUI.CurrentTheme`), and the components draw with them.

mod action_button;
pub mod button;
pub mod checkbox;
pub mod combo_box;
pub mod form;
pub mod popup_menu;
pub mod current_theme;
pub mod fonts;
mod icon;
pub mod scrollbar;
pub mod text_field;
pub mod text_metrics;
mod theme;

pub use action_button::ActionButton;

/// Runs the IntelliJ action with this id (from a menu or the keymap). The focused component gets
/// it first and handles the ids it implements.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = jolt, no_json)]
pub struct PerformAction {
    pub id: gpui::SharedString,
}
pub use icon::{Icon, icon};
pub use jolt_icons::expui as icons;
pub use jolt_theme::{Insets, Size};
pub use text_metrics::FontMetrics;
pub use theme::{ActiveTheme, Theme, edges, editor_font, hsla, styled_editor_font};

use gpui::{App, Hsla, IntoElement, ParentElement, Styled, div};

/// Loads the bundled fonts and makes `theme_id` the active theme. Call once at startup.
pub fn init(theme_id: &str, cx: &mut App) -> Result<(), jolt_theme::ThemeError> {
    fonts::load(cx);
    scrollbar::watch_style(cx);
    combo_box::bind_keys(cx);
    Theme::set(theme_id, cx)
}

/// A toolbar separator (`ActionToolbarImpl.MySeparator`): 7px wide with a line 3px in, from 2px
/// below the top of a toolbar button to 3px above its bottom.
pub fn toolbar_separator(theme: &Theme) -> impl IntoElement {
    let height = current_theme::action_button::size(theme);
    div()
        .w(gpui::px(7.))
        .h(height)
        .flex_none()
        .relative()
        .child(
            div()
                .absolute()
                .left(gpui::px(3.))
                .top(gpui::px(2.))
                .w(gpui::px(1.))
                .h(height - gpui::px(5.))
                .bg(current_theme::action_button::separator(theme)),
        )
}

/// A one pixel line, `vertical` or horizontal.
pub fn separator(color: Hsla, vertical: bool) -> impl IntoElement {
    let line = div().flex_none().bg(color);
    if vertical { line.w(gpui::px(1.)).h_full() } else { line.h(gpui::px(1.)).w_full() }
}
