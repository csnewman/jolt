// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ide/ui/laf/LafManagerImpl.kt (autodetect, syncTheme).

//! Sync with OS (`LafManager.autodetect`): the theme follows the system's light or dark
//! appearance, with the preferred theme for each.

use std::time::Duration;

use gpui::{App, Global, WindowAppearance};
use jolt_ui::{ActiveTheme, Theme};

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeSync {
    pub enabled: bool,
    pub preferred_dark: String,
    pub preferred_light: String,
}

impl Default for ThemeSync {
    fn default() -> Self {
        Self { enabled: false, preferred_dark: "Islands Dark".into(), preferred_light: "Islands Light".into() }
    }
}

impl Global for ThemeSync {}

impl ThemeSync {
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_default()
    }

    /// The theme for the system's appearance.
    pub fn expected_theme(&self, cx: &App) -> String {
        let dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        if dark { self.preferred_dark.clone() } else { self.preferred_light.clone() }
    }
}

/// `syncTheme`: switches to the preferred theme of the system's appearance when syncing.
pub fn sync(cx: &mut App) {
    let settings = ThemeSync::get(cx);
    if !settings.enabled {
        return;
    }
    let expected = settings.expected_theme(cx);
    if cx.theme().id() != expected
        && let Err(error) = Theme::set(&expected, cx)
    {
        log::error!("cannot load theme {expected:?}: {error}");
    }
}

/// Checks the system's appearance every second, as it can change at any time.
pub fn watch(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            cx.update(sync);
        }
    })
    .detach();
}
