// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ide/ui/laf/UiThemeProviderListManager.kt.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/resources/intellij.platform.ide.impl.xml (theme providers).

use crate::bean::{ThemeBean, import_from_parent_theme, read_theme};
use crate::{Os, ThemeError, UiTheme};

/// A theme shipped inside the binary.
#[derive(Clone, Copy, Debug)]
pub struct BundledTheme {
    pub id: &'static str,
    pub json: &'static str,
}

pub const DARCULA_ID: &str = "Darcula";
pub const INTELLIJ_ID: &str = "IntelliJ";
pub const EXPERIMENTAL_DARK_ID: &str = "ExperimentalDark";
pub const EXPERIMENTAL_LIGHT_ID: &str = "ExperimentalLight";
pub const EXPERIMENTAL_LIGHT_WITH_LIGHT_HEADER_ID: &str = "ExperimentalLightWithLightHeader";
pub const ISLANDS_DARK_ID: &str = "Islands Dark";
pub const ISLANDS_LIGHT_ID: &str = "Islands Light";

/// The parent of a dark theme that names none.
pub const DEFAULT_DARK_PARENT_THEME: &str = DARCULA_ID;
/// The parent of a light theme that names none.
pub const DEFAULT_LIGHT_PARENT_THEME: &str = INTELLIJ_ID;

/// The theme a new installation starts with (`DefaultNewUiThemeStrategy`).
pub fn default_theme_id(dark: bool) -> &'static str {
    if dark { ISLANDS_DARK_ID } else { ISLANDS_LIGHT_ID }
}

pub const BUNDLED_THEMES: &[BundledTheme] = &[
    BundledTheme { id: DARCULA_ID, json: include_str!("../themes/darcula.theme.json") },
    BundledTheme { id: INTELLIJ_ID, json: include_str!("../themes/intellijlaf.theme.json") },
    BundledTheme { id: EXPERIMENTAL_LIGHT_ID, json: include_str!("../themes/expUI_light.theme.json") },
    BundledTheme {
        id: EXPERIMENTAL_LIGHT_WITH_LIGHT_HEADER_ID,
        json: include_str!("../themes/expUI_light_with_light_header.theme.json"),
    },
    BundledTheme { id: EXPERIMENTAL_DARK_ID, json: include_str!("../themes/expUI_dark.theme.json") },
    BundledTheme { id: ISLANDS_DARK_ID, json: include_str!("../themes/ManyIslandsDark.theme.json") },
    BundledTheme { id: ISLANDS_LIGHT_ID, json: include_str!("../themes/ManyIslandsLight.theme.json") },
];

pub fn find_bundled_theme(id: &str) -> Option<&'static BundledTheme> {
    BUNDLED_THEMES.iter().find(|theme| theme.id == id)
}

/// Loads a bundled theme with its whole parent chain.
pub fn load_theme(id: &str, os: Os) -> Result<UiTheme, ThemeError> {
    let bean = load_bean(id, os, 0)?;
    Ok(UiTheme::new(id, bean, None))
}

/// Reads a theme and merges in its parents, nearest first.
fn load_bean(id: &str, os: Os, depth: usize) -> Result<ThemeBean, ThemeError> {
    if depth > BUNDLED_THEMES.len() {
        return Err(ThemeError::ParentCycle(id.to_owned()));
    }
    let theme = find_bundled_theme(id).ok_or_else(|| ThemeError::NotFound(id.to_owned()))?;
    let mut bean = read_theme(theme.json, os)?;

    let default_parent = if bean.dark { DEFAULT_DARK_PARENT_THEME } else { DEFAULT_LIGHT_PARENT_THEME };
    let parent_id = match bean.parent_theme.clone() {
        Some(parent) => Some(parent),
        None if id != DARCULA_ID && id != default_parent => Some(default_parent.to_owned()),
        None => None,
    };
    if let Some(parent_id) = parent_id {
        let parent = load_bean(&parent_id, os, depth + 1)?;
        import_from_parent_theme(&mut bean, &parent);
    }
    Ok(bean)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Insets, UiDefaults};

    #[test]
    fn every_bundled_theme_loads() {
        for theme in BUNDLED_THEMES {
            let loaded = load_theme(theme.id, Os::Mac).unwrap();
            let defaults = UiDefaults::from_theme(&loaded, false);
            assert!(defaults.len() > 500, "{} has only {} keys", theme.id, defaults.len());
        }
    }

    #[test]
    fn islands_dark_resolves_through_its_parents() {
        let theme = load_theme(ISLANDS_DARK_ID, Os::Mac).unwrap();
        assert!(theme.is_dark());
        assert_eq!(theme.name(), "Islands Dark");
        let defaults = UiDefaults::from_theme(&theme, false);

        // Defined by Islands Dark itself.
        assert_eq!(defaults.int("Island.arc"), Some(20));
        assert_eq!(defaults.insets("EditorTabs.tabInsets"), Some(Insets::new(-6, 8, -6, 8)));
        // Named colors resolve to real colors.
        let main = defaults.color("MainWindow.background").unwrap();
        let tool_window = defaults.color("ToolWindow.background").unwrap();
        assert_eq!(main.a, 0xFF);
        assert_ne!(main, tool_window);
        // Keys inherited from the New UI Dark parent are present.
        assert!(defaults.color("Tree.background").is_some());
        assert!(!theme.icon_color_palette().is_empty());
    }

    #[test]
    fn compact_mode_uses_compact_values() {
        let theme = load_theme(ISLANDS_DARK_ID, Os::Mac).unwrap();
        let defaults = UiDefaults::from_theme(&theme, true);
        assert_eq!(defaults.int("Island.arc"), Some(16));
    }

    #[test]
    fn islands_light_is_light() {
        let theme = load_theme(ISLANDS_LIGHT_ID, Os::Mac).unwrap();
        assert!(!theme.is_dark());
        let defaults = UiDefaults::from_theme(&theme, false);
        let background = defaults.color("MainWindow.background").unwrap();
        assert!(background.r > 0x80, "{background:?} should be light");
        assert_eq!(background.a, 0xFF);
    }
}
