// Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/toolWindow/defaultToolWindowlayoutProvider.kt.

//! Tool window descriptions and the default New UI layout.

use gpui::SharedString;
use jolt_ui::icons::toolwindows;

/// The side of the frame a tool window docks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Debug)]
pub struct ToolWindowInfo {
    pub id: &'static str,
    pub title: SharedString,
    pub icon: &'static str,
    pub anchor: Anchor,
    /// Shares the docking area with the other tool window of the same anchor (the second half).
    pub split: bool,
    pub visible: bool,
    /// Text shown while the tool window has no content.
    pub empty_text: SharedString,
    /// Its content starts with a toolbar of its own (`ToolWindow.hasTopToolbar`), which the
    /// header's bottom line divides from the header.
    pub top_toolbar: bool,
}

impl ToolWindowInfo {
    fn new(id: &'static str, title: &'static str, icon: &'static str, anchor: Anchor) -> Self {
        Self {
            id,
            title: title.into(),
            icon,
            anchor,
            split: false,
            visible: false,
            empty_text: "Nothing to show".into(),
            top_toolbar: false,
        }
    }

    fn top_toolbar(mut self) -> Self {
        self.top_toolbar = true;
        self
    }

    fn split(mut self) -> Self {
        self.split = true;
        self
    }

    fn visible(mut self) -> Self {
        self.visible = true;
        self
    }

    fn empty_text(mut self, text: &'static str) -> Self {
        self.empty_text = text.into();
        self
    }
}

pub const PROJECT: &str = "Project";

/// The default New UI layout (`addPlatformDefaultsV2`), limited to the tool windows that ship
/// with the platform.
pub fn default_layout() -> Vec<ToolWindowInfo> {
    use Anchor::*;
    vec![
        ToolWindowInfo::new(PROJECT, "Project", toolwindows::PROJECT, Left).visible(),
        ToolWindowInfo::new("Commit", "Commit", toolwindows::COMMIT, Left).empty_text("No changes").top_toolbar(),
        ToolWindowInfo::new("Structure", "Structure", toolwindows::STRUCTURE, Left).split(),
        ToolWindowInfo::new("Notifications", "Notifications", toolwindows::NOTIFICATIONS, Right)
            .empty_text("No notifications"),
        ToolWindowInfo::new("Version Control", "Git", toolwindows::VCS, Bottom).empty_text("No commits"),
        ToolWindowInfo::new("Problems View", "Problems", toolwindows::PROBLEMS, Bottom)
            .empty_text("No problems found"),
        ToolWindowInfo::new("Terminal", "Terminal", toolwindows::TERMINAL, Bottom),
        ToolWindowInfo::new("Services", "Services", toolwindows::SERVICES, Bottom)
            .empty_text("No services configured"),
    ]
}
