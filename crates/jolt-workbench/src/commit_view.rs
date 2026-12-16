// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/vcs-impl/src/com/intellij/openapi/vcs/changes/ChangesViewManager.java
// - platform/vcs-impl/src/com/intellij/openapi/vcs/changes/ChangesViewCommitPanelSplitter.kt
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesTreeCellRenderer.kt
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesBrowserNode.java
// - platform/vcs-impl/src/com/intellij/vcs/commit/NonModalCommitPanel.kt
// - platform/vcs-impl/src/com/intellij/vcs/commit/CommitActionsPanel.kt
// - platform/vcs-impl/src/com/intellij/vcs/commit/ToggleAmendCommitModeAction.kt

//! The Commit tool window (`ChangesViewManager` with the non-modal commit panel): a toolbar, the
//! local changes as a tree with inclusion check boxes, and under a splitter the amend option,
//! the commit message and the commit buttons.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use jolt_editor::{Document, Editor};
use jolt_git::{FileStatus, Repository, Status};
use jolt_ui::button::Button;
use jolt_ui::checkbox::CheckBox;
use jolt_ui::current_theme::{tree, window as window_theme};
use jolt_ui::icons::general;
use jolt_ui::{ActionButton, ActiveTheme, FontMetrics, icon, toolbar_separator};

use crate::project_view::{OpenFile, file_icon_for};

/// The toolbar's height and insets (`ActionToolbarImpl` with `JBUI.Borders.empty(5, 7)`).
const TOOLBAR_HEIGHT: f32 = 34.;
const TOOLBAR_INSET_X: f32 = 7.;
/// An action button's cell (`ActionToolbar.DEFAULT_MINIMUM_BUTTON_SIZE` with its insets).
const BUTTON_WIDTH: f32 = 26.;
const BUTTON_HEIGHT: f32 = 24.;
/// The tree's insets (`ChangesTree`: `JBUI.Borders.empty(4, 12)`) under the 1 pixel inset of its
/// panel, its rows and the renderer's offsets as measured on the reference build: depth 1 at 31,
/// 19 more per level.
const TREE_TOP: f32 = 1. + 4.;
const ROW_HEIGHT: f32 = 24.;
const RENDERER_X: f32 = 31.;
const LEVEL_INDENT: f32 = 19.;
/// The inclusion check box's width in a row (`ThreeStateCheckBox`).
const CHECKBOX_WIDTH: f32 = 24.;
/// `ChangesViewCommitPanelSplitter`: the changes take this much of the height.
const PROPORTION: f32 = 0.6;
/// The commit panel's parts: the status row with the amend option, the message's insets, and
/// the actions row (`CommitActionsPanel`, `JBUI.Borders.empty(3, 9, 3, 12)`).
const STATUS_HEIGHT: f32 = 34.;
const MESSAGE_INSET_Y: f32 = 6.;
const MESSAGE_INSET_X: f32 = 14.;
const ACTIONS_HEIGHT: f32 = 40.;

/// A node of the changes tree.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Node {
    /// The default changelist, "Changes".
    Changes,
    UnversionedFiles,
    Change(PathBuf),
    Unversioned(PathBuf),
}

pub struct CommitView {
    root: PathBuf,
    repository: Option<Repository>,
    status: Status,
    error: Option<SharedString>,
    /// The files included in the commit, by path from the root.
    included: HashSet<PathBuf>,
    expanded: HashSet<Node>,
    selected: Option<Node>,
    amend: bool,
    message: Entity<Editor>,
    focus_handle: gpui::FocusHandle,
}

impl EventEmitter<OpenFile> for CommitView {}

impl gpui::Focusable for CommitView {
    fn focus_handle(&self, _: &gpui::App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl CommitView {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let message = cx.new(|cx| {
            let mut editor = Editor::new(Arc::new(Document::from_text("")), window, cx);
            editor.set_embedded("Commit Message", cx);
            editor
        });
        let mut view = Self {
            repository: Repository::discover(&root),
            root,
            status: Status::default(),
            error: None,
            included: HashSet::new(),
            expanded: HashSet::from([Node::Changes]),
            selected: None,
            amend: false,
            message,
            focus_handle: cx.focus_handle(),
        };
        view.refresh(cx);
        view
    }

    /// Reads the repository's status again (`ChangesView.Refresh`), off the main thread.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(repository) = self.repository.clone() else { return };
        let task = cx.background_spawn(async move { repository.status() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(status) => {
                        // Files that no longer change leave the commit.
                        let present: HashSet<&PathBuf> =
                            status.changes.iter().map(|change| &change.path).chain(&status.unversioned).collect();
                        this.included.retain(|path| present.contains(path));
                        this.status = status;
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The rows of the tree, depth first: each node with its depth.
    fn rows(&self) -> Vec<(Node, usize)> {
        let mut rows = Vec::new();
        let mut changes: Vec<&jolt_git::Change> = self.status.changes.iter().collect();
        changes.sort_by_key(|change| file_sort_key(&change.path));
        if !changes.is_empty() {
            rows.push((Node::Changes, 1));
            if self.expanded.contains(&Node::Changes) {
                rows.extend(changes.iter().map(|change| (Node::Change(change.path.clone()), 2)));
            }
        }
        if !self.status.unversioned.is_empty() {
            rows.push((Node::UnversionedFiles, 1));
            if self.expanded.contains(&Node::UnversionedFiles) {
                let mut files: Vec<&PathBuf> = self.status.unversioned.iter().collect();
                files.sort_by_key(|path| file_sort_key(path));
                rows.extend(files.into_iter().map(|path| (Node::Unversioned(path.clone()), 2)));
            }
        }
        rows
    }

    /// The files under a node.
    fn files(&self, node: &Node) -> Vec<PathBuf> {
        match node {
            Node::Changes => self.status.changes.iter().map(|change| change.path.clone()).collect(),
            Node::UnversionedFiles => self.status.unversioned.clone(),
            Node::Change(path) | Node::Unversioned(path) => vec![path.clone()],
        }
    }

    /// A node's check box state (`ChangesTree.getNodeStatus`): `Some(true)` all included,
    /// `Some(false)` none, `None` some.
    fn inclusion(&self, node: &Node) -> Option<bool> {
        let files = self.files(node);
        let count = files.iter().filter(|path| self.included.contains(*path)).count();
        if count == files.len() {
            Some(true)
        } else if count == 0 {
            Some(false)
        } else {
            None
        }
    }

    fn toggle_inclusion(&mut self, node: &Node, cx: &mut Context<Self>) {
        let files = self.files(node);
        if self.inclusion(node) == Some(true) {
            for path in &files {
                self.included.remove(path);
            }
        } else {
            self.included.extend(files);
        }
        cx.notify();
    }

    fn toggle_expanded(&mut self, node: &Node, cx: &mut Context<Self>) {
        if !self.expanded.remove(node) {
            self.expanded.insert(node.clone());
        }
        cx.notify();
    }

    /// `ToggleAmendCommitModeAction`: amending puts the last commit's message in an empty
    /// message field.
    fn set_amend(&mut self, amend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.amend = amend;
        if amend
            && self.message.read(cx).text().is_empty()
            && let Some(repository) = &self.repository
            && let Ok(message) = repository.last_commit_message()
        {
            self.set_message(&message, window, cx);
        }
        cx.notify();
    }

    fn set_message(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let message = cx.new(|cx| {
            let mut editor = Editor::new(Arc::new(Document::from_text(text)), window, cx);
            editor.set_embedded("Commit Message", cx);
            editor
        });
        self.message = message;
    }

    /// Commits the included files with the message (`GitCheckinEnvironment.commit`): unversioned
    /// ones are added first.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repository) = self.repository.clone() else { return };
        let message = self.message.read(cx).text();
        if self.included.is_empty() || message.trim().is_empty() {
            return;
        }
        let unversioned: Vec<PathBuf> =
            self.status.unversioned.iter().filter(|path| self.included.contains(*path)).cloned().collect();
        let paths: Vec<PathBuf> = self.included.iter().cloned().collect();
        let amend = self.amend;
        let result = repository.add(&unversioned).and_then(|_| repository.commit(&message, &paths, amend));
        match result {
            Ok(()) => {
                self.included.clear();
                self.amend = false;
                self.set_message("", window, cx);
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string().into()),
        }
        self.refresh(cx);
        cx.notify();
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, path: &'static str| {
            div().flex_none().w(px(BUTTON_WIDTH)).h(px(BUTTON_HEIGHT)).flex().items_center().justify_center().child(ActionButton::new(id, path))
        };
        let separator = toolbar_separator(cx.theme());
        let this = cx.weak_entity();
        let expand = this.clone();
        div()
            .flex_none()
            .h(px(TOOLBAR_HEIGHT))
            .px(px(TOOLBAR_INSET_X))
            .py(px(5.))
            .flex()
            .child(button("changes-refresh", "expui/general/refresh.svg").on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                this.update(cx, |this, cx| this.refresh(cx)).ok();
            }))
            .child(button("changes-revert", "expui/vcs/revert.svg"))
            .child(button("changes-diff", "expui/vcs/diff.svg"))
            .child(button("changes-shelve", "expui/vcs/shelve.svg"))
            .child(button("changes-view-options", "expui/general/show.svg"))
            .child(separator)
            .child(button("changes-locate", general::LOCATE))
            .child(button("changes-expand", general::EXPAND_ALL).on_mouse_up(gpui::MouseButton::Left, {
                let expand = expand.clone();
                move |_, _, cx| {
                    expand
                        .update(cx, |this, cx| {
                            this.expanded.extend([Node::Changes, Node::UnversionedFiles]);
                            cx.notify();
                        })
                        .ok();
                }
            }))
            .child(button("changes-collapse", general::COLLAPSE_ALL).on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                expand
                    .update(cx, |this, cx| {
                        this.expanded.clear();
                        cx.notify();
                    })
                    .ok();
            }))
        .into_any_element()
    }

    fn render_row(&self, node: Node, depth: usize, index: usize, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(ROW_HEIGHT as i32);
        let grey = window_theme::info_foreground(theme);
        let renderer_x = RENDERER_X + LEVEL_INDENT * (depth - 1) as f32;
        let is_group = matches!(node, Node::Changes | Node::UnversionedFiles);
        let selected = self.selected.as_ref() == Some(&node);
        let selection = tree::selection_background(theme, focused);
        let thin_space = " \u{2009}";

        // The text: a group's name and its count, a file's name in its status color and the
        // folder it is in.
        let (name, weight, color, suffix, file_icon_path) = match &node {
            Node::Changes => {
                let count = self.status.changes.len();
                ("Changes".to_string(), FontWeight::SEMIBOLD, tree::foreground(theme), format!("{thin_space}{}", files_count(count)), None)
            }
            Node::UnversionedFiles => {
                let count = self.status.unversioned.len();
                ("Unversioned Files".to_string(), FontWeight::NORMAL, tree::foreground(theme), format!("{thin_space}{}", files_count(count)), None)
            }
            Node::Change(path) | Node::Unversioned(path) => {
                let status = match &node {
                    Node::Change(_) => self.status.changes.iter().find(|change| &change.path == path).map(|change| change.status),
                    _ => None,
                };
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let parent = presentable_parent(&self.root, path);
                (name.clone(), FontWeight::NORMAL, status_color(status, theme), format!("{thin_space}{parent}"), Some(file_icon_for(&self.root.join(path))))
            }
        };
        let text_x = renderer_x + CHECKBOX_WIDTH + 2. + if file_icon_path.is_some() { 16. + 2. } else { 0. } + 1.;
        let inclusion = self.inclusion(&node);
        let checkbox_icon = match inclusion {
            Some(true) => "dark/checkBoxSelected.svg",
            Some(false) => "dark/checkBox.svg",
            None => "dark/checkBoxIndeterminateSelected.svg",
        };
        let expanded = self.expanded.contains(&node);
        let row_node = node.clone();
        let check_node = node.clone();
        let chevron_node = node.clone();
        div()
            .id(("change-row", index))
            .relative()
            .h(px(ROW_HEIGHT))
            .w_full()
            .when(selected, |row| {
                row.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(12.))
                        .right(px(12.))
                        .rounded(tree::selection_radius(theme))
                        .bg(selection),
                )
            })
            .when(is_group, |row| {
                let path = if expanded { general::CHEVRON_DOWN } else { general::CHEVRON_RIGHT };
                row.child(
                    div()
                        .id(("change-chevron", index))
                        .absolute()
                        .left(px(renderer_x - 18.))
                        .top(px((ROW_HEIGHT - 16.) / 2.))
                        .size(px(16.))
                        .child(icon(path))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.toggle_expanded(&chevron_node, cx);
                        })),
                )
            })
            .child(
                div()
                    .id(("change-check", index))
                    .absolute()
                    .left(px(renderer_x))
                    .top(px((ROW_HEIGHT - jolt_ui::checkbox::ICON_SIZE) / 2.))
                    .size(px(jolt_ui::checkbox::ICON_SIZE))
                    .child(icon(checkbox_icon).size(px(jolt_ui::checkbox::ICON_SIZE)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.toggle_inclusion(&check_node, cx);
                    })),
            )
            .children(file_icon_path.map(|path| {
                div().absolute().left(px(renderer_x + CHECKBOX_WIDTH + 2.)).top(px((ROW_HEIGHT - 16.) / 2.)).child(icon(path))
            }))
            .child(
                div()
                    .absolute()
                    .left(px(text_x))
                    .top(metrics.top_for_baseline(baseline))
                    .line_height(metrics.line_height())
                    .flex()
                    .whitespace_nowrap()
                    .child(div().font_weight(weight).text_color(color).child(name))
                    .child(div().text_color(grey).child(suffix)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.selected = Some(row_node.clone());
                if event.click_count() == 2 {
                    match &row_node {
                        Node::Change(path) | Node::Unversioned(path) => cx.emit(OpenFile(this.root.join(path))),
                        group => this.toggle_expanded(&group.clone(), cx),
                    }
                }
                cx.notify();
            }))
        .into_any_element()
    }

    fn render_commit_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let ring = theme.color_or("Component.borderColor", 0x40434A);
        let amend_link = theme.color_or("Link.activeForeground", 0x71A1FE);
        let amend = CheckBox::new("amend", "Amend", self.amend).on_toggle({
            let this = cx.weak_entity();
            move |checked, window, cx| {
                this.update(cx, |this, cx| this.set_amend(checked, window, cx)).ok();
            }
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            // The status row: the amend option and the message history.
            .child(
                div()
                    .flex_none()
                    .h(px(STATUS_HEIGHT))
                    .pl(px(1. + 7. + 1.))
                    .pt(px(2.))
                    .flex()
                    .items_center()
                    .child(div().h(px(24.)).flex().items_center().child(amend))
                    .child(
                        div()
                            .ml(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .text_color(amend_link)
                            .child("last commit")
                            .child(icon(general::CHEVRON_DOWN)),
                    )
                    .child(
                        div()
                            .ml(px(8.))
                            .w(px(BUTTON_WIDTH))
                            .h(px(BUTTON_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ActionButton::new("message-history", "expui/general/history.svg")),
                    ),
            )
            // The message, in its insets.
            .child(
                // The editor fills the insets, with its 6 pixel left inset (`EditorImpl`'s scroll
                // pane); the rounded border is 2 pixels outside it.
                div().flex_1().min_h_0().px(px(MESSAGE_INSET_X)).py(px(MESSAGE_INSET_Y)).child(
                    div()
                        .relative()
                        .size_full()
                        .child(div().absolute().top(px(-2.)).left(px(-2.)).right(px(-2.)).bottom(px(-2.)).rounded(px(4.)).border_1().border_color(ring))
                        .child(div().absolute().top_0().left_0().right_0().bottom_0().pl(px(6.)).child(self.message.clone())),
                ),
            )
            // The actions row.
            .child(
                div()
                    .flex_none()
                    .h(px(ACTIONS_HEIGHT))
                    .pl(px(9.))
                    .pr(px(12.))
                    .pt(px(3.))
                    .flex()
                    .child(Button::new("commit", "Commit").on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))))
                    .child(Button::new("commit-and-push", "Commit and Push…"))
                    .child(div().flex_1())
                    .child(
                        div()
                            .mt(px(5.))
                            .w(px(BUTTON_WIDTH))
                            .h(px(BUTTON_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ActionButton::new("commit-options", "expui/general/settings.svg")),
                    )

            )
        .into_any_element()
    }
}

impl Render for CommitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let divider = theme.color_or("OnePixelDivider.background", 0x26282C);
        let focused = self.focus_handle.contains_focused(window, cx);
        let empty = self.status.changes.is_empty() && self.status.unversioned.is_empty();
        let info = window_theme::info_foreground(theme);
        let rows = self.rows();
        let mut row_elements = Vec::new();
        for (index, (node, depth)) in rows.into_iter().enumerate() {
            row_elements.push(self.render_row(node, depth, index, focused, cx));
        }
        let commit_panel = self.render_commit_panel(cx);
        let toolbar = self.render_toolbar(cx);
        let changes = div()
            .id("changes-tree")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(TREE_TOP))
            .when(empty, |tree| {
                tree.flex().items_center().justify_center().text_color(info).child(match &self.error {
                    Some(error) => error.clone(),
                    None if self.repository.is_none() => "No version control".into(),
                    None => "No changes".into(),
                })
            })
            .children(row_elements);
        div()
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(div().flex_basis(px(0.)).flex_grow(PROPORTION).flex_shrink(1.).min_h_0().flex().flex_col().child(changes))
                    .child(div().flex_none().h(px(1.)).bg(divider))
                    .child(div().flex_basis(px(0.)).flex_grow(1. - PROPORTION).flex_shrink(1.).min_h_0().child(commit_panel)),
            )
    }
}

/// `changes.nodetitle.changecount`.
fn files_count(count: usize) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

/// Files sort by name, case-insensitively, then by path (`ChangesComparator`).
fn file_sort_key(path: &Path) -> (String, String) {
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    (name, path.to_string_lossy().to_lowercase())
}

/// The folder a file is in, as `VcsPresentablePath` shows it: relative to the project, or the
/// project's name for files at its root.
fn presentable_parent(root: &Path, path: &Path) -> String {
    match path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        Some(parent) => parent.to_string_lossy().into_owned(),
        None => root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// `FileStatus.getColor`: the scheme's `FILESTATUS_*` colors; unversioned files are `UNKNOWN`.
pub(crate) fn status_color(status: Option<FileStatus>, theme: &jolt_ui::Theme) -> Hsla {
    let (key, fallback) = match status {
        Some(FileStatus::Modified) => ("FILESTATUS_MODIFIED", 0x6C95EB),
        Some(FileStatus::Added) => ("FILESTATUS_ADDED", 0x5FB865),
        Some(FileStatus::Deleted) => ("FILESTATUS_DELETED", 0x6F737A),
        Some(FileStatus::Conflict) => ("FILESTATUS_MERGED_WITH_CONFLICTS", 0xDB5C5C),
        None => ("FILESTATUS_UNKNOWN", 0xD1675A),
    };
    theme.scheme_color(key).unwrap_or_else(|| gpui::rgb(fallback).into())
}
