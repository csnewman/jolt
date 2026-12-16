//! The settings pages Jolt has ported, by their configurable ids.

mod font;

use gpui::{AnyView, App, AppContext as _, Context, Entity};

use crate::SettingsDialog;

pub use font::FontPage;

/// A page of the dialog (`Configurable`): created when first shown and kept until the dialog
/// closes, so its edits survive switching pages.
pub enum Page {
    Font(Entity<FontPage>),
}

impl Page {
    /// The page for a configurable id, if Jolt has ported it.
    pub fn create(id: &str, cx: &mut App) -> Option<Self> {
        match id {
            "editor.preferences.fonts.default" => Some(Self::Font(cx.new(FontPage::new))),
            _ => None,
        }
    }

    /// Re-renders the dialog when the page changes, for its Apply button.
    pub fn observe(&self, cx: &mut Context<SettingsDialog>) {
        match self {
            Self::Font(page) => cx.observe(page, |_, _, cx| cx.notify()).detach(),
        }
    }

    pub fn view(&self) -> AnyView {
        match self {
            Self::Font(page) => page.clone().into(),
        }
    }

    /// `Configurable.NoMargin`: the page fills its area without the (11, 16, 16, 16) border.
    pub fn no_margin(&self) -> bool {
        matches!(self, Self::Font(_))
    }

    pub fn is_modified(&self, cx: &App) -> bool {
        match self {
            Self::Font(page) => page.read(cx).is_modified(cx),
        }
    }

    pub fn apply(&self, cx: &mut App) {
        match self {
            Self::Font(page) => page.update(cx, |page, cx| page.apply(cx)),
        }
    }

    pub fn reset(&self, cx: &mut App) {
        match self {
            Self::Font(page) => page.update(cx, |page, cx| page.reset(cx)),
        }
    }
}
