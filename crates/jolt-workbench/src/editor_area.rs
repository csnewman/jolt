// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/application/impl/islands/IslandsTabPainter.kt
// - platform/platform-impl/src/com/intellij/openapi/fileEditor/impl/EditorEmptyTextPainter.java

//! The editor area: editor tabs over the open file's editor.

use std::path::{Path, PathBuf};

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px, relative,
};
use jolt_editor::{Editor, Opened};
use jolt_ui::current_theme::{editor, editor_tabs};
use jolt_ui::icons::general;
use jolt_ui::{ActiveTheme, icon};

use crate::project_view::file_icon;

enum TabContent {
    Editor(Entity<Editor>),
    /// A file the editor cannot show, and why.
    Notice(SharedString),
}

struct EditorTab {
    path: PathBuf,
    name: SharedString,
    content: TabContent,
}

pub struct EditorArea {
    root: PathBuf,
    tabs: Vec<EditorTab>,
    active: Option<usize>,
    focus_handle: FocusHandle,
}

impl Focusable for EditorArea {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EditorArea {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        Self { root, tabs: Vec::new(), active: None, focus_handle: cx.focus_handle() }
    }

    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let index = match self.tabs.iter().position(|tab| tab.path == path) {
            Some(index) => index,
            None => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let content = match jolt_editor::document::open(&path) {
                    Opened::Text(document) => TabContent::Editor(cx.new(|cx| Editor::new(document, window, cx))),
                    Opened::TooLarge { size } => TabContent::Notice(
                        format!("The file is too large to open in the editor ({:.1} MB)", size as f64 / (1024. * 1024.)).into(),
                    ),
                    Opened::Binary => TabContent::Notice("The file is not text".into()),
                    Opened::Error(error) => TabContent::Notice(format!("Cannot open the file: {error}").into()),
                };
                let insert_at = self.active.map_or(self.tabs.len(), |active| active + 1);
                self.tabs.insert(insert_at, EditorTab { path, name: name.into(), content });
                insert_at
            }
        };
        self.activate(index, window, cx);
    }

    /// Selects tab `index` and focuses its editor.
    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = Some(index);
        match self.tabs.get(index).map(|tab| &tab.content) {
            Some(TabContent::Editor(editor)) => window.focus(&editor.focus_handle(cx), cx),
            _ => window.focus(&self.focus_handle, cx),
        }
        cx.notify();
    }

    fn close(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.active = match self.active {
            _ if self.tabs.is_empty() => None,
            Some(active) if active > index => Some(active - 1),
            Some(active) => Some(active.min(self.tabs.len() - 1)),
            None => None,
        };
        cx.notify();
    }

    /// The open file's path relative to the project root, for the status bar breadcrumbs.
    pub fn active_path(&self) -> Option<&Path> {
        let tab = self.tabs.get(self.active?)?;
        Some(tab.path.strip_prefix(&self.root).unwrap_or(&tab.path))
    }

    fn render_tab(&self, index: usize, focused: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let tab = &self.tabs[index];
        let selected = self.active == Some(index);
        let group = SharedString::from(format!("editor-tab-{index}"));
        let insets = editor_tabs::tab_insets(theme);
        let hover = editor_tabs::hover_background(theme);
        let foreground =
            if selected { editor_tabs::selected_foreground(theme) } else { editor_tabs::foreground(theme) };

        let close = div()
            .id(("close-tab", index))
            .flex_none()
            .size(px(16.))
            .rounded(px(3.))
            .child(icon(general::CLOSE_SMALL))
            .when(!selected, |d| d.invisible().group_hover(group.clone(), |s| s.visible()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.close(index, cx)));

        div()
            .id(("editor-tab", index))
            .group(group)
            .h_full()
            .flex()
            .items_center()
            .px(editor_tabs::pill_h_offset(theme))
            .child(
                div()
                    .h(editor_tabs::pill_height(theme))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(insets.left)
                    .pr(px(4.))
                    .rounded(editor_tabs::pill_radius(theme))
                    .border_1()
                    .text_color(foreground)
                    .map(|d| {
                        if selected {
                            d.bg(editor_tabs::selected_background(theme, focused))
                                .border_color(editor_tabs::selected_border(theme, focused))
                        } else {
                            d.border_color(gpui::transparent_black()).hover(move |s| s.bg(hover))
                        }
                    })
                    .child(icon(file_icon(&tab.name)))
                    .child(div().whitespace_nowrap().child(tab.name.clone()))
                    .child(close),
            )
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close(index, cx)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.activate(index, window, cx)))
    }

    fn render_notice(&self, text: SharedString, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(editor::empty_text_foreground(theme))
            .child(text)
    }

    /// The hints painted on an empty editor area (`EditorEmptyTextPainter`): 16pt text with 1.8
    /// line spacing, the lines left-aligned in a block centered horizontally, the first baseline
    /// at 37.5% of the height. Each hint is the action and its shortcut.
    fn render_empty(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let text = editor::empty_text_foreground(theme);
        let shortcut = editor::empty_text_shortcut_foreground(theme);
        let line_height = px(36.);
        let hint = |action: &'static str, keys: &'static str| {
            div()
                .flex()
                .gap(px(10.))
                .child(div().text_color(text).child(action))
                .child(div().text_color(shortcut).child(keys))
        };
        div().size_full().relative().child(
            div()
                .absolute()
                .left_0()
                .right_0()
                // Moves the first line up so its baseline, not its top, sits at 37.5%.
                .top(relative(0.375))
                .mt(-(line_height / 2. + px(6.)))
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .text_size(px(16.))
                        .line_height(line_height)
                        .child(hint("Search Everywhere", "⇧ ⇧"))
                        .child(hint("Go to File", "⇧⌘O"))
                        .child(hint("Recent Files", "⌘E"))
                        .child(hint("Navigation Bar", "⌘↑"))
                        .child(div().text_color(text).child("Drop files here to open them")),
                ),
        )
    }
}

impl Render for EditorArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.contains_focused(window, cx);
        let cx: &Context<Self> = cx;
        let theme = cx.theme();
        let tabs_height = editor_tabs::height(theme);
        let tabs: Vec<_> = (0..self.tabs.len()).map(|index| self.render_tab(index, focused, cx)).collect();

        let content = match self.active.and_then(|index| self.tabs.get(index)).map(|tab| &tab.content) {
            Some(TabContent::Editor(editor)) => editor.clone().into_any_element(),
            Some(TabContent::Notice(text)) => self.render_notice(text.clone(), cx).into_any_element(),
            None => self.render_empty(cx).into_any_element(),
        };

        div()
            .id("editor-area")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .when(!tabs.is_empty(), |d| {
                d.child(
                    div()
                        .id("editor-tabs")
                        .h(tabs_height)
                        .flex_none()
                        .flex()
                        .pl(px(3.))
                        .overflow_x_scroll()
                        .children(tabs),
                )
            })
            .child(div().flex_1().min_h_0().child(content))
    }
}
