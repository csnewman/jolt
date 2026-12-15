// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/util/ui/src/com/intellij/util/ui/JBUI.java (CurrentTheme)
// - platform/platform-impl/src/com/intellij/openapi/application/impl/islands/IslandsUICustomization.kt

//! Theme keys and their fallbacks for each part of the UI, mirroring `JBUI.CurrentTheme`.
//!
//! Each function reads one value from the active theme and falls back to the default IntelliJ
//! uses in code. Colors given as `0xRRGGBB` fallbacks are the dark variants; they only matter for
//! themes that leave the key out.

use gpui::{Edges, Hsla, Pixels, px};
use jolt_theme::{Insets, Size};

use crate::Theme;

/// IntelliJ's `arc` values are corner diameters; gpui wants radii.
fn radius(arc: i32) -> Pixels {
    px(arc as f32 / 2.0)
}

pub mod window {
    use super::*;

    /// The frame behind the islands (`MainWindow.background`).
    pub fn background(t: &Theme) -> Hsla {
        t.color_chain(&["MainWindow.background", "Panel.background"], 0x2B2D30)
    }

    pub fn foreground(t: &Theme) -> Hsla {
        t.color_chain(&["Label.foreground", "*.foreground"], 0xDFE1E5)
    }

    /// Secondary text, such as hints and empty-state text (`Label.infoForeground`).
    pub fn info_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["Label.infoForeground", "Component.infoForeground"], 0x6F737A)
    }

    pub fn disabled_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["Label.disabledForeground", "*.disabledForeground"], 0x5A5D63)
    }

    pub fn separator(t: &Theme) -> Hsla {
        t.color_or("Separator.separatorColor", 0x393B40)
    }
}

pub mod islands {
    use super::*;

    /// Corner radius of an island (`Island.arc`).
    pub fn radius(t: &Theme) -> Pixels {
        super::radius(t.int("Island.arc", 20))
    }

    /// Space each island keeps to its neighbors: half of `Island.borderWidth`, so two islands are
    /// `Island.borderWidth` apart.
    pub fn margin(t: &Theme) -> Pixels {
        px((t.int("Island.borderWidth", 6) as f32 / 2.0).ceil())
    }

    /// `Island.ToolWindow.insets`: where tool window content starts inside the island component.
    pub fn tool_window_insets(t: &Theme) -> Edges<Pixels> {
        t.insets("Island.ToolWindow.insets", Insets::all(3))
    }

    /// `Island.Editor.insets`: where the editors start inside the island component. One pixel less
    /// than the frame, so the editors' outer pixels lie under it.
    pub fn editor_insets(t: &Theme) -> Edges<Pixels> {
        t.insets("Island.Editor.insets", Insets::all(2))
    }

    pub fn border_color(t: &Theme) -> Hsla {
        t.color_opt("Island.borderColor").unwrap_or_else(|| super::window::background(t))
    }
}

pub mod main_toolbar {
    use super::*;

    pub fn background(t: &Theme, active: bool) -> Hsla {
        let key = if active { "MainToolbar.background" } else { "MainToolbar.inactiveBackground" };
        t.color_opt(key).unwrap_or_else(|| super::window::background(t))
    }

    pub fn foreground(t: &Theme) -> Hsla {
        t.color_chain(&["MainToolbar.foreground", "Label.foreground"], 0xDFE1E5)
    }

    /// The toolbar height: the height of a title pane button (`TitlePane.Button.preferredSize`).
    pub fn height(t: &Theme) -> Pixels {
        t.size("TitlePane.Button.preferredSize", Size::new(40, 40)).height
    }

    /// `MainToolbar.Button.size`.
    pub fn button_size(t: &Theme) -> Pixels {
        t.size("MainToolbar.Button.size", Size::new(30, 30)).height
    }

    pub fn button_radius(t: &Theme) -> Pixels {
        radius(t.int("MainToolbar.Button.arc", 12))
    }

    pub fn icon_hover_background(t: &Theme) -> Hsla {
        t.color_chain(&["MainToolbar.Dropdown.transparentHoverBackground", "MainToolbar.Icon.hoverBackground"], 0x4C5052)
    }

    pub fn icon_pressed_background(t: &Theme) -> Hsla {
        t.color_chain(&["MainToolbar.Icon.pressedBackground", "ActionButton.pressedBackground"], 0x5C6164)
    }

    pub mod dropdown {
        use super::*;

        /// Padding inside a dropdown widget such as the project or branch selector.
        pub fn border_insets(t: &Theme) -> Edges<Pixels> {
            t.insets("MainToolbar.Dropdown.borderInsets", Insets::new(5, 10, 5, 6))
        }

        pub fn radius(t: &Theme) -> Pixels {
            super::radius(t.int("MainToolbar.Dropdown.arc", 12))
        }

        pub fn hover_background(t: &Theme) -> Hsla {
            t.color_chain(&["MainToolbar.Dropdown.transparentHoverBackground", "MainToolbar.Dropdown.hoverBackground"], 0x393B40)
        }

        pub fn pressed_background(t: &Theme) -> Hsla {
            t.color_chain(&["MainToolbar.Dropdown.pressedBackground", "ActionButton.pressedBackground"], 0x43454A)
        }
    }
}

pub mod run_widget {
    use super::*;

    /// The stroke color of the Run and Debug buttons (`RunWidget.runIconColor`).
    pub fn run_icon_color(t: &Theme) -> Hsla {
        t.color_or("RunWidget.runIconColor", 0x5FAD65)
    }

    /// The stroke color of the other run widget buttons (`RunWidget.iconColor`).
    pub fn icon_color(t: &Theme) -> Hsla {
        t.color_or("RunWidget.iconColor", 0xFFFFFF)
    }
}

pub mod action_button {
    use super::*;

    pub fn hover_background(t: &Theme) -> Hsla {
        t.color_or("ActionButton.hoverBackground", 0x393B40)
    }

    pub fn pressed_background(t: &Theme) -> Hsla {
        t.color_or("ActionButton.pressedBackground", 0x43454A)
    }

    /// The square size of a toolbar action button (`ActionToolbar.experimentalToolbarMinimumButtonSize`).
    pub fn size(t: &Theme) -> Pixels {
        t.size("ActionToolbar.experimentalToolbarMinimumButtonSize", Size::new(26, 26)).height
    }

    pub fn radius(t: &Theme) -> Pixels {
        super::radius(t.int("ActionButton.arc", 8))
    }

    /// `JBUI.CurrentTheme.Toolbar.SEPARATOR_COLOR`.
    pub fn separator(t: &Theme) -> Hsla {
        t.color_chain(&["ToolBar.separatorColor", "Separator.separatorColor"], 0x43454A)
    }
}

pub mod tool_window {
    use super::*;

    pub fn background(t: &Theme) -> Hsla {
        t.color_chain(&["ToolWindow.background", "*.background"], 0x2B2D30)
    }

    /// `JBUI.CurrentTheme.ToolWindow.headerHeight` (`defaultHeaderHeight` is 41).
    pub fn header_height(t: &Theme) -> Pixels {
        t.px("ToolWindow.Header.height", 41)
    }

    pub fn header_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["ToolWindow.Header.foreground", "Label.foreground"], 0xDFE1E5)
    }

    /// `ToolWindow.Header.labelLeftRightInsets`: space left of the title and right of it.
    pub fn header_label_insets(t: &Theme) -> Edges<Pixels> {
        t.insets("ToolWindow.Header.labelLeftRightInsets", Insets::new(0, 12, 0, 16))
    }

    pub fn header_toolbar_insets(t: &Theme) -> Edges<Pixels> {
        t.insets("ToolWindow.Header.toolbarLeftRightInsets", Insets::new(0, 12, 0, 8))
    }

    pub mod stripe {
        use super::*;

        pub fn background(t: &Theme) -> Hsla {
            t.color_opt("ToolWindow.Stripe.background").unwrap_or_else(|| super::super::window::background(t))
        }

        pub fn separator(t: &Theme) -> Hsla {
            t.color_or("ToolWindow.Stripe.separatorColor", 0x393B40)
        }

        /// `StripeToolbar.Button.size`: the cell each stripe button takes (37x40 in Islands).
        pub fn button_size(t: &Theme) -> gpui::Size<Pixels> {
            t.size("StripeToolbar.Button.size", Size::new(40, 40))
        }

        pub fn icon_size(t: &Theme) -> Pixels {
            t.px("StripeToolbar.Button.iconSize", 20)
        }

        /// Space between the cell edge and the button's background, for the left or right stripe.
        pub fn icon_padding(t: &Theme, left: bool) -> Edges<Pixels> {
            let key = if left {
                "StripeToolbar.Button.leftStripeIcon.padding"
            } else {
                "StripeToolbar.Button.rightStripeIcon.padding"
            };
            t.insets(key, Insets::all(5))
        }

        pub fn button_radius(t: &Theme) -> Pixels {
            super::super::radius(t.int("Button.ToolWindow.arc", if t.is_compact() { 8 } else { 12 }))
        }

        pub fn button_hover_background(t: &Theme) -> Hsla {
            t.color_chain(&["ToolWindow.Button.hoverBackground", "ActionButton.hoverBackground"], 0x393B40)
        }

        pub fn button_selected_background(t: &Theme) -> Hsla {
            t.color_or("ToolWindow.Button.selectedBackground", 0x3573F0)
        }

        pub fn button_selected_foreground(t: &Theme) -> Hsla {
            t.color_or("ToolWindow.Button.selectedForeground", 0xFFFFFF)
        }

        /// A visible tool window without focus shows its button pushed (`SquareStripeButtonLook`).
        pub fn button_pushed_background(t: &Theme) -> Hsla {
            super::super::action_button::pressed_background(t)
        }

        pub fn button_pushed_border(t: &Theme) -> Hsla {
            t.color_or("ActionButton.pressedBorderColor", 0x5C6164)
        }
    }
}

pub mod editor_tabs {
    use super::*;

    pub fn background(t: &Theme) -> Hsla {
        t.color_chain(&["EditorTabs.background", "ToolWindow.background"], 0x1E1F22)
    }

    /// Height of the tab row (`JBUI.CurrentTheme.TabbedPane.TAB_HEIGHT` in the New UI).
    pub fn height(t: &Theme) -> Pixels {
        t.px("EditorTabs.tabHeight", if t.is_compact() { 32 } else { 40 })
    }

    /// `EditorTabs.tabInsets`. The Islands theme uses negative vertical insets; only the
    /// horizontal ones apply here.
    pub fn tab_insets(t: &Theme) -> Edges<Pixels> {
        t.insets("EditorTabs.tabInsets", Insets::new(-4, 12, -4, 12))
    }

    pub fn foreground(t: &Theme) -> Hsla {
        t.color_chain(&["EditorTabs.foreground", "Label.foreground"], 0xDFE1E5)
    }

    pub fn selected_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["EditorTabs.underlinedTabForeground", "EditorTabs.selectedForeground", "Label.foreground"], 0xFFFFFF)
    }

    /// Islands tab painter: the selected tab's fill and border, when the editor is focused.
    pub fn selected_background(t: &Theme, active: bool) -> Hsla {
        if active {
            t.color_or("EditorTabs.underlinedTabBackground", 0x343E51)
        } else {
            t.color_or("EditorTabs.inactiveUnderlinedTabBackground", 0x2B2D30)
        }
    }

    pub fn selected_border(t: &Theme, active: bool) -> Hsla {
        if active {
            t.color_or("EditorTabs.underlinedBorderColor", 0x7F99C3)
        } else {
            t.color_or("EditorTabs.inactiveUnderlinedTabBorderColor", 0x7F99C3)
        }
    }

    pub fn hover_background(t: &Theme) -> Hsla {
        t.color_or("EditorTabs.hoverBackground", 0x343E51)
    }

    /// Height of a tab's rounded background: 28, or 24 in compact mode (`IslandsTabPainter`).
    pub fn pill_height(t: &Theme) -> Pixels {
        px(if t.is_compact() { 24. } else { 28. })
    }

    /// Horizontal gap around a tab's rounded background (`IslandsTabPainter.getHOffsetUnscaled`).
    pub fn pill_h_offset(t: &Theme) -> Pixels {
        px(if t.is_compact() { 2. } else { 4. })
    }

    /// The rounded background uses the main toolbar button arc.
    pub fn pill_radius(t: &Theme) -> Pixels {
        super::main_toolbar::button_radius(t)
    }
}

pub mod status_bar {
    use super::*;

    pub fn background(t: &Theme) -> Hsla {
        t.color_opt("StatusBar.background").unwrap_or_else(|| super::window::background(t))
    }

    /// An estimate of the status bar's height, for clamping layout. The status bar computes its real
    /// height from the font (`IdeStatusBarImpl.getPreferredSize`).
    pub fn height(t: &Theme) -> Pixels {
        px(if t.is_compact() { 24. } else { 30. })
    }

    /// `StatusBar.borderColor`, painted `StatusBar.topBorderWidth` thick along the top.
    pub fn border_color(t: &Theme) -> Hsla {
        t.color_or("StatusBar.borderColor", 0x919191)
    }

    pub fn widget_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["StatusBar.Widget.foreground", "Label.foreground"], 0xCED0D6)
    }

    pub fn widget_hover_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["StatusBar.Widget.hoverForeground", "Label.foreground"], 0xDFE1E5)
    }

    pub fn widget_hover_background(t: &Theme) -> Hsla {
        t.color_or("StatusBar.Widget.hoverBackground", 0x393B40)
    }

    pub fn breadcrumbs_foreground(t: &Theme) -> Hsla {
        t.color_chain(&["StatusBar.Breadcrumbs.foreground", "Label.foreground"], 0xCED0D6)
    }
}

pub mod tree {
    use super::*;

    pub fn row_height(t: &Theme) -> Pixels {
        t.px("Tree.rowHeight", 24)
    }

    /// Indent per nesting level: `Tree.leftChildIndent` + `Tree.rightChildIndent`.
    pub fn child_indent(t: &Theme) -> Pixels {
        px((t.int("Tree.leftChildIndent", 7) + t.int("Tree.rightChildIndent", 11)) as f32)
    }

    pub fn foreground(t: &Theme) -> Hsla {
        t.color_chain(&["Tree.foreground", "Label.foreground"], 0xDFE1E5)
    }

    pub fn selection_background(t: &Theme, focused: bool) -> Hsla {
        if focused {
            t.color_or("Tree.selectionBackground", 0x2E436E)
        } else {
            t.color_or("Tree.selectionInactiveBackground", 0x43454A)
        }
    }

    pub fn hover_background(t: &Theme) -> Hsla {
        t.color_chain(&["Tree.hoverBackground", "List.hoverBackground"], 0x2E3035)
    }
}

pub mod editor {
    use super::*;

    /// `EditorColorsScheme.getDefaultBackground`: the scheme's `TEXT` background.
    pub fn background(t: &Theme) -> Hsla {
        t.scheme_attributes("TEXT").and_then(|text| text.background).map(crate::hsla).unwrap_or_else(|| super::editor_tabs::background(t))
    }

    /// `EditorColorsScheme.getDefaultForeground`: the scheme's `TEXT` foreground.
    pub fn foreground(t: &Theme) -> Hsla {
        t.scheme_attributes("TEXT")
            .and_then(|text| text.foreground)
            .map(crate::hsla)
            .unwrap_or_else(|| t.color_chain(&["Editor.foreground", "*.foreground"], 0xBCBEC4))
    }

    /// Text of the empty editor's hints (`EditorEmptyTextPainter`).
    pub fn empty_text_foreground(t: &Theme) -> Hsla {
        super::window::info_foreground(t)
    }

    pub fn empty_text_shortcut_foreground(t: &Theme) -> Hsla {
        t.color_or("Shortcut.foreground", 0xDFE1E5)
    }
}
