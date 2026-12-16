// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/actionSystem/impl/ActionToolbarImpl.kt
// - platform/platform-api/src/com/intellij/openapi/actionSystem/ActionToolbar.java (DEFAULT_MINIMUM_BUTTON_SIZE)
// - platform/util/ui/src/com/intellij/util/ui/JBUI.java (CurrentTheme.Toolbar.horizontalToolbarInsets)

//! A horizontal toolbar of action buttons (`ActionToolbarImpl`): its insets, each button in a cell
//! of the minimum button size and its insets, separators between groups, the buttons centered
//! vertically in a toolbar taller than it needs.

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px};

use crate::ActiveTheme;

/// `ToolBar.horizontalToolbarInsets` in the New UI.
pub const INSET_X: f32 = 7.;
pub const INSET_Y: f32 = 5.;
/// A button's cell: `DEFAULT_MINIMUM_BUTTON_SIZE` (22) with the button's insets (1, 2).
pub const BUTTON_WIDTH: f32 = 22. + 2. * 2.;
pub const BUTTON_HEIGHT: f32 = 22. + 2. * 1.;
/// The toolbar's preferred height.
pub const HEIGHT: f32 = BUTTON_HEIGHT + 2. * INSET_Y;

enum Item {
    Button(AnyElement),
    Separator,
    /// The gap before a second toolbar at the panel's right end (`TreeActionsToolbarPanel`).
    Spacer,
}

#[derive(IntoElement)]
pub struct ActionToolbar {
    items: Vec<Item>,
    height: f32,
}

impl Default for ActionToolbar {
    fn default() -> Self {
        Self::new()
    }
}

impl ActionToolbar {
    pub fn new() -> Self {
        Self { items: Vec::new(), height: HEIGHT }
    }

    /// The height the toolbar is laid out at, when its panel makes it taller than it needs.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// A button (an `ActionButton`), in its cell.
    pub fn button(mut self, button: impl IntoElement) -> Self {
        self.items.push(Item::Button(button.into_any_element()));
        self
    }

    /// `ActionToolbarImpl.MySeparator`.
    pub fn separator(mut self) -> Self {
        self.items.push(Item::Separator);
        self
    }

    /// The rest of the buttons at the right end, as a second toolbar there.
    pub fn spacer(mut self) -> Self {
        self.items.push(Item::Spacer);
        self
    }
}

impl RenderOnce for ActionToolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let items: Vec<AnyElement> = self
            .items
            .into_iter()
            .map(|item| match item {
                Item::Button(button) => div()
                    .flex_none()
                    .w(px(BUTTON_WIDTH))
                    .h(px(BUTTON_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(button)
                    .into_any_element(),
                Item::Separator => crate::toolbar_separator_sized(px(BUTTON_HEIGHT), theme).into_any_element(),
                // The right toolbar's own left inset and the left one's right inset meet here.
                Item::Spacer => div().flex_1().into_any_element(),
            })
            .collect();
        // The buttons are centered in the height left inside the insets.
        div().flex_none().h(px(self.height)).px(px(INSET_X)).flex().items_center().children(items)
    }
}
