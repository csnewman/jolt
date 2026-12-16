// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/vcs-impl/src/com/intellij/openapi/vcs/changes/ChangesViewManager.java
// - platform/vcs-impl/src/com/intellij/openapi/vcs/changes/ChangesViewCommitPanelSplitter.kt
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesTreeCellRenderer.kt
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesBrowserNode.java
// - platform/vcs-impl/src/com/intellij/vcs/commit/NonModalCommitPanel.kt
// - platform/vcs-impl/src/com/intellij/vcs/commit/CommitActionsPanel.kt
// - platform/vcs-impl/src/com/intellij/vcs/commit/ToggleAmendCommitModeAction.kt
// - platform/vcs-impl/src/com/intellij/vcs/commit/CommitStatusPanel.kt
// - platform/vcs-impl/src/com/intellij/openapi/vcs/changes/ui/CommitLegendPanel.kt
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/HoverChangesTree.kt
// - platform/util/ui/src/com/intellij/ui/SmartExpander.java
// - plugins/git4idea/backend/src/index/ui/GitStagePanel.kt
// - plugins/git4idea/backend/src/index/actions/StagingAreaOperation.kt

//! The Commit tool window (`ChangesViewManager` with the non-modal commit panel): a toolbar, the
//! local changes as a tree with inclusion check boxes, and under a splitter the amend option,
//! the commit message and the commit buttons. With the staging area enabled it shows the staging
//! area instead (`GitStagePanel`): the staged and unstaged changes, staged and unstaged from the
//! tree, and the commit takes what is staged.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FontWeight, Global, Hsla, InteractiveElement as _,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, px,
};
use jolt_editor::{Document, Editor};
use jolt_git::{FileStatus, Repository, Status, StatusRecord};
use jolt_ui::button::Button;
use jolt_ui::checkbox::CheckBox;
use jolt_ui::current_theme::{action_button, tree, window as window_theme};
use jolt_ui::icons::{general, nodes};
use jolt_ui::{ActionButton, ActiveTheme, FontMetrics, icon, toolbar_separator};

use crate::project_view::{OpenFile, file_icon_for};
use crate::stage_tree::{self, Kind, NodeId, Operation};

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
/// The expand control's place before the renderer (`ClassicPainter`: the control sits at the
/// left indent less half its width, the renderer a whole level's indent further).
const CONTROL_OFFSET: f32 = LEVEL_INDENT;
/// The inclusion check box's width in a row (`ThreeStateCheckBox`).
const CHECKBOX_WIDTH: f32 = 24.;
/// `ChangesViewCommitPanelSplitter`: the changes take this much of the height.
const PROPORTION: f32 = 0.6;
/// The staging area's splitter (`git.stage.tree.message.splitter`, vertical).
const STAGE_PROPORTION: f32 = 0.7;
/// The width of the amend option's toolbar left of the commit legend (`CommitStatusPanel`): its
/// insets, the amend panel and the history button.
const STATUS_TOOLBAR_WIDTH: f32 = 7. + 170. + 26. + 7.;
/// The hover button's cell at a row's right end (`HoverChangesTree.getComponentWidth`): the icon
/// and 2 pixels, the tree having no transparent scroll bar.
const HOVER_ICON_WIDTH: f32 = 16. + 2.;
/// The commit panel's parts: the status row with the amend option, the message's insets, and
/// the actions row (`CommitActionsPanel`, `JBUI.Borders.empty(3, 9, 3, 12)`).
const STATUS_HEIGHT: f32 = 34.;
const MESSAGE_INSET_Y: f32 = 6.;
const MESSAGE_INSET_X: f32 = 14.;
const ACTIONS_HEIGHT: f32 = 40.;

/// What a refresh read: the changes, or the staging area's records.
enum Refreshed {
    Status(Status),
    Records(Vec<StatusRecord>),
}

/// A node of the changes tree.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Node {
    /// The default changelist, "Changes".
    Changes,
    UnversionedFiles,
    Change(PathBuf),
    Unversioned(PathBuf),
}

/// The version control options the workbench follows, set from the Git settings
/// (`GitVcsApplicationSettings`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VcsSettings {
    /// "Enable staging area": the Commit tool window shows the staging area.
    pub staging_area: bool,
}

impl Global for VcsSettings {}

impl VcsSettings {
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

/// The staging area's tree (`GitStageTree`) and its state.
#[derive(Default)]
struct Stage {
    records: Vec<StatusRecord>,
    nodes: Vec<stage_tree::Node>,
    expanded: HashSet<NodeId>,
    selected: Option<NodeId>,
    /// The row under the mouse, and whether the mouse is on its hover button.
    hovered: Option<NodeId>,
    on_hover_button: bool,
}

pub struct CommitView {
    root: PathBuf,
    repository: Option<Repository>,
    /// Whether the staging area is shown (`GitStagingAreaCommitMode`).
    staging: bool,
    status: Status,
    stage: Stage,
    error: Option<SharedString>,
    /// The files included in the commit, by path from the root.
    included: HashSet<PathBuf>,
    expanded: HashSet<Node>,
    selected: Option<Node>,
    amend: bool,
    message: Entity<Editor>,
    /// The view's size at the last layout: the width for the commit legend, the height for the
    /// splitter.
    width: f32,
    height: f32,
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
        cx.observe_global::<VcsSettings>(|this, cx| {
            let staging = VcsSettings::get(cx).staging_area;
            if staging != this.staging {
                this.staging = staging;
                this.refresh(cx);
            }
        })
        .detach();
        let mut view = Self {
            repository: Repository::discover(&root),
            root,
            staging: VcsSettings::get(cx).staging_area,
            status: Status::default(),
            stage: Stage::default(),
            error: None,
            included: HashSet::new(),
            expanded: HashSet::from([Node::Changes]),
            selected: None,
            amend: false,
            message,
            width: 0.,
            height: 0.,
            focus_handle: cx.focus_handle(),
        };
        view.refresh(cx);
        view
    }

    /// Reads the repository's status again (`ChangesView.Refresh`), off the main thread: the
    /// changes, or the staging area's records.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(repository) = self.repository.clone() else { return };
        let staging = self.staging;
        let task = cx.background_spawn(async move {
            if staging { repository.status_records().map(Refreshed::Records) } else { repository.status().map(Refreshed::Status) }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(Refreshed::Status(status)) => {
                        // Files that no longer change leave the commit.
                        let present: HashSet<&PathBuf> =
                            status.changes.iter().map(|change| &change.path).chain(&status.unversioned).collect();
                        this.included.retain(|path| present.contains(path));
                        this.status = status;
                        this.error = None;
                    }
                    Ok(Refreshed::Records(records)) => {
                        this.set_records(records);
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

    /// A path from the repository root as an absolute path.
    fn absolute(&self, path: &Path) -> PathBuf {
        match &self.repository {
            Some(repository) => repository.root().join(path),
            None => self.root.join(path),
        }
    }

    /// Rebuilds the staging tree (`GitStageTree.rebuildTree`). A kind that gets files expands
    /// (`GitStageTreeStateStrategy`); the rest keeps its state.
    fn set_records(&mut self, records: Vec<StatusRecord>) {
        let module = self
            .repository
            .as_ref()
            .and_then(|repository| self.root.strip_prefix(repository.root()).ok())
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let name = self.root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let before: HashSet<Kind> =
            self.stage.nodes.iter().filter(|node| !node.is_leaf()).map(|node| node.id.kind()).collect();
        self.stage.nodes = stage_tree::build(&records, &module, &name);
        self.stage.records = records;
        let new: Vec<NodeId> = self
            .stage
            .nodes
            .iter()
            .filter(|node| !node.is_leaf() && !before.contains(&node.id.kind()))
            .map(|node| node.id.clone())
            .collect();
        for id in new {
            self.stage_expand(&id);
        }
    }

    /// Expands a node of the staging tree, and its only child if it has one (`SmartExpander`).
    fn stage_expand(&mut self, id: &NodeId) {
        self.stage.expanded.insert(id.clone());
        let only = stage_tree::find(&self.stage.nodes, id)
            .filter(|node| node.children.len() == 1 && !node.children[0].is_leaf())
            .map(|node| node.children[0].id.clone());
        if let Some(child) = only {
            self.stage_expand(&child);
        }
    }

    /// Collapses a node of the staging tree and the nodes under it (`SmartExpander`).
    fn stage_collapse(&mut self, id: &NodeId) {
        fn ids(node: &stage_tree::Node, out: &mut Vec<NodeId>) {
            out.push(node.id.clone());
            for child in &node.children {
                ids(child, out);
            }
        }
        let mut under = Vec::new();
        if let Some(node) = stage_tree::find(&self.stage.nodes, id) {
            ids(node, &mut under);
        }
        for id in under {
            self.stage.expanded.remove(&id);
        }
    }

    fn stage_toggle(&mut self, id: &NodeId, cx: &mut Context<Self>) {
        if self.stage.expanded.contains(id) {
            self.stage_collapse(id);
        } else {
            self.stage_expand(id);
        }
        cx.notify();
    }

    /// Stages or unstages files (`performStageOperation`), off the main thread, then reads the
    /// state again.
    fn perform(&mut self, operation: Operation, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(repository) = self.repository.clone() else { return };
        if paths.is_empty() {
            return;
        }
        let task = cx.background_spawn(async move {
            match operation {
                Operation::Add => repository.add(&paths),
                Operation::Reset => repository.reset(&paths),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Err(error) = result {
                    log::error!("{error}");
                    this.error = Some(error.to_string().into());
                }
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    /// `GitStageTrackedAction`: stages every tracked file with unstaged changes.
    fn stage_tracked(&mut self, cx: &mut Context<Self>) {
        let paths = self.stage.records.iter().filter(|record| record.unstaged_status().is_some()).map(|record| record.path.clone()).collect();
        self.perform(Operation::Add, paths, cx);
    }

    /// `GitStashSilentlyAction`: stashes the changes without asking.
    fn stash(&mut self, cx: &mut Context<Self>) {
        let Some(repository) = self.repository.clone() else { return };
        let task = cx.background_spawn(async move { repository.stash() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Err(error) = result {
                    log::error!("{error}");
                }
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The changes the commit takes, for its legend (`ChangeInfoCalculator`): added, modified and
    /// deleted files, and the unversioned files it adds.
    fn legend_counts(&self) -> (usize, usize, usize, usize) {
        let statuses: Vec<FileStatus> = if self.staging {
            self.stage.records.iter().filter_map(StatusRecord::staged_status).collect()
        } else {
            self.status.changes.iter().filter(|change| self.included.contains(&change.path)).map(|change| change.status).collect()
        };
        let count = |status| statuses.iter().filter(|&&s| s == status).count();
        let unversioned =
            if self.staging { 0 } else { self.status.unversioned.iter().filter(|path| self.included.contains(*path)).count() };
        (count(FileStatus::Added), count(FileStatus::Modified), count(FileStatus::Deleted), unversioned)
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
        let amend = self.amend;
        let result = if self.staging {
            // `GitStageCommitWorkflow`: the commit takes what is staged.
            let staged = self.stage.records.iter().any(|record| record.staged_status().is_some());
            if !staged || message.trim().is_empty() {
                return;
            }
            repository.commit_staged(&message, amend)
        } else {
            if self.included.is_empty() || message.trim().is_empty() {
                return;
            }
            let unversioned: Vec<PathBuf> =
                self.status.unversioned.iter().filter(|path| self.included.contains(*path)).cloned().collect();
            let paths: Vec<PathBuf> = self.included.iter().cloned().collect();
            repository.add(&unversioned).and_then(|_| repository.commit(&message, &paths, amend))
        };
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

    /// The staging area's toolbar (`Git.Stage.Toolbar` and the tree actions): refresh, stage the
    /// tracked files, stash, the view options, expand and collapse all.
    fn render_stage_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let cell = |button: ActionButton| {
            div().flex_none().w(px(BUTTON_WIDTH)).h(px(BUTTON_HEIGHT)).flex().items_center().justify_center().child(button)
        };
        let this = cx.weak_entity();
        let has_unstaged = self.stage.records.iter().any(|record| record.unstaged_status().is_some());
        let has_changes = self.stage.records.iter().any(|record| record.is_tracked());
        let action = |handler: fn(&mut CommitView, &mut Context<CommitView>)| {
            let this = this.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                this.update(cx, handler).ok();
            }
        };
        div()
            .flex_none()
            .h(px(TOOLBAR_HEIGHT))
            .px(px(TOOLBAR_INSET_X))
            .py(px(5.))
            .flex()
            .child(cell(ActionButton::new("stage-refresh", "expui/general/refresh.svg").on_click(action(|view, cx| view.refresh(cx)))))
            .child(cell(
                ActionButton::new("stage-add-tracked", general::ADD)
                    .disabled(!has_unstaged)
                    .on_click(action(|view, cx| view.stage_tracked(cx))),
            ))
            .child(cell(ActionButton::new("stage-stash", "new/stash.svg").disabled(!has_changes).on_click(action(|view, cx| view.stash(cx)))))
            // `Git.Stage.Ui.Settings`, a popup group: its button has the dropdown mark.
            .child(cell(ActionButton::new("stage-view-options", "expui/general/show.svg").dropdown(true)))
            .child(cell(ActionButton::new("stage-expand", general::EXPAND_ALL).on_click(action(|view, cx| {
                fn all(nodes: &[stage_tree::Node], out: &mut Vec<NodeId>) {
                    for node in nodes.iter().filter(|node| !node.is_leaf()) {
                        out.push(node.id.clone());
                        all(&node.children, out);
                    }
                }
                let mut ids = Vec::new();
                all(&view.stage.nodes, &mut ids);
                view.stage.expanded.extend(ids);
                cx.notify();
            }))))
            .child(cell(ActionButton::new("stage-collapse", general::COLLAPSE_ALL).on_click(action(|view, cx| {
                view.stage.expanded.clear();
                cx.notify();
            }))))
            .into_any_element()
    }

    /// A row of the staging tree (`ChangesBrowserNodeRenderer` with `HoverChangesTree`'s
    /// button): no check boxes, the module and folders with their icons and counts, and on the
    /// row under the mouse or the selected one a button that stages or unstages its files.
    fn render_stage_row(
        &self,
        node: &stage_tree::Node,
        depth: usize,
        index: usize,
        focused: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(ROW_HEIGHT as i32);
        let grey = window_theme::info_foreground(theme);
        let foreground = tree::foreground(theme);
        let renderer_x = RENDERER_X + LEVEL_INDENT * (depth - 1) as f32;
        let selected = self.stage.selected.as_ref() == Some(&node.id);
        let selection = tree::selection_background(theme, focused);
        let thin_space = " \u{2009}";
        let count = if node.files > 0 && node.file.is_none() { format!("{thin_space}{}", files_count(node.files)) } else { String::new() };

        // The text, as each node renders it: a kind in bold with its count, the module with its
        // count and its folder, a folder with its count, a file in its status color.
        let (texts, node_icon): (Vec<(String, FontWeight, Hsla)>, Option<SharedString>) = match &node.id {
            NodeId::Kind(_) => (vec![(node.text.clone(), FontWeight::SEMIBOLD, foreground), (count, FontWeight::NORMAL, grey)], None),
            NodeId::Module(_) => (
                vec![
                    (node.text.clone(), FontWeight::NORMAL, foreground),
                    (count, FontWeight::NORMAL, grey),
                    (format!("{thin_space}{}", node.text), FontWeight::NORMAL, grey),
                ],
                Some(nodes::MODULE.into()),
            ),
            NodeId::Directory(..) => {
                (vec![(node.text.clone(), FontWeight::NORMAL, foreground), (count, FontWeight::NORMAL, grey)], Some(nodes::FOLDER.into()))
            }
            NodeId::File(_, _, path) => {
                let status = node.file.as_ref().and_then(|file| file.status);
                (vec![(node.text.clone(), FontWeight::NORMAL, status_color(status, theme))], Some(file_icon_for(&self.absolute(path)).into()))
            }
        };
        let text_x = renderer_x + 2. + if node_icon.is_some() { 16. + 2. } else { 0. } + 1.;
        let expanded = self.stage.expanded.contains(&node.id);
        let hovered = self.stage.hovered.as_ref() == Some(&node.id);
        let operation = if hovered || selected { Operation::of(node) } else { None };
        let on_button = hovered && self.stage.on_hover_button;
        let button_background = if selected { selection } else { jolt_ui::current_theme::tool_window::background(theme) };
        let hover_background = action_button::hover_background(theme);
        let paths: Vec<PathBuf> = node.all_files().into_iter().map(|file| file.path.clone()).collect();
        let is_file = node.file.is_some();
        let row_id = node.id.clone();
        let hover_id = node.id.clone();
        let chevron_id = node.id.clone();
        let button_id = node.id.clone();
        div()
            .id(("stage-row", index))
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
            .when(!node.is_leaf(), |row| {
                let path = if expanded { general::CHEVRON_DOWN } else { general::CHEVRON_RIGHT };
                row.child(
                    div()
                        .id(("stage-chevron", index))
                        .absolute()
                        .left(px(renderer_x - CONTROL_OFFSET))
                        .top(px((ROW_HEIGHT - 16.) / 2.))
                        .size(px(16.))
                        .child(icon(path))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.stage_toggle(&chevron_id, cx);
                        })),
                )
            })
            .children(node_icon.map(|path| div().absolute().left(px(renderer_x + 2.)).top(px((ROW_HEIGHT - 16.) / 2.)).child(icon(path))))
            .child(
                fragments(texts, window, cx)
                    .absolute()
                    .left(px(text_x))
                    .top(metrics.top_for_baseline(baseline))
                    .line_height(metrics.line_height()),
            )
            .children(operation.map(|operation| {
                div()
                    .id(("stage-hover-button", index))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(px(HOVER_ICON_WIDTH))
                    .bg(button_background)
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px((ROW_HEIGHT - 16.) / 2.))
                            .size(px(16.))
                            .rounded(px(4.))
                            .when(on_button, |cell| cell.bg(hover_background))
                            .child(icon(operation.icon())),
                    )
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        this.stage.on_hover_button = *hovered;
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        let _ = &button_id;
                        this.perform(operation, paths.clone(), cx);
                    }))
            }))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.stage.hovered = Some(hover_id.clone());
                } else if this.stage.hovered.as_ref() == Some(&hover_id) {
                    this.stage.hovered = None;
                    this.stage.on_hover_button = false;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.stage.selected = Some(row_id.clone());
                if event.click_count() == 2 {
                    match &row_id {
                        NodeId::File(_, _, path) if is_file => cx.emit(OpenFile(this.absolute(path))),
                        id => this.stage_toggle(&id.clone(), cx),
                    }
                }
                cx.notify();
            }))
            .into_any_element()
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
            // `ChangesView.ViewOptions`, a popup group: its button has the dropdown mark.
            .child(
                div()
                    .flex_none()
                    .w(px(BUTTON_WIDTH))
                    .h(px(BUTTON_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ActionButton::new("changes-view-options", "expui/general/show.svg").dropdown(true)),
            )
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

    fn render_row(&self, node: Node, depth: usize, index: usize, focused: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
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
                (name.clone(), FontWeight::NORMAL, status_color(status, theme), format!("{thin_space}{parent}"), Some(file_icon_for(&self.absolute(path))))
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
                        .left(px(renderer_x - CONTROL_OFFSET))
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
                fragments(vec![(name, weight, color), (suffix, FontWeight::NORMAL, grey)], window, cx)
                    .absolute()
                    .left(px(text_x))
                    .top(metrics.top_for_baseline(baseline))
                    .line_height(metrics.line_height()),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.selected = Some(row_node.clone());
                if event.click_count() == 2 {
                    match &row_node {
                        Node::Change(path) | Node::Unversioned(path) => cx.emit(OpenFile(this.absolute(path))),
                        group => this.toggle_expanded(&group.clone(), cx),
                    }
                }
                cx.notify();
            }))
        .into_any_element()
    }

    /// The commit legend (`CommitLegendComponent`) at the status row's right: what the commit
    /// takes, in the status colors, compact when the full text does not fit.
    fn render_legend(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        let (added, modified, deleted, unversioned) = self.legend_counts();
        let added_number = match (added, unversioned) {
            (0, 0) => String::new(),
            (new, 0) | (0, new) => format_int(new),
            (new, unversioned) => format!("{}+{}", format_int(new), format_int(unversioned)),
        };
        let number = |count: usize| if count > 0 { format_int(count) } else { String::new() };
        let chunks = [
            (added_number, "added", "+", FileStatus::Added),
            (number(modified), "modified", "*", FileStatus::Modified),
            (number(deleted), "deleted", "-", FileStatus::Deleted),
        ];
        let chunks: Vec<_> = chunks.into_iter().filter(|(value, ..)| !value.is_empty()).collect();
        if chunks.is_empty() {
            return None;
        }
        let full: Vec<String> = chunks.iter().map(|(value, label, ..)| format!("{value} {label}")).collect();
        let font = gpui::font(theme.ui_font_family.clone());
        let full_width = f32::from(jolt_ui::text_metrics::java_string_width(&full.join(SEPARATOR), &font, theme.ui_font_size, window));
        let available = self.width - 1. - 12. - STATUS_TOOLBAR_WIDTH;
        let compact = full_width > available;
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(STATUS_HEIGHT as i32);
        let foreground = window_theme::foreground(theme);
        let mut texts = Vec::new();
        for (i, (value, label, compact_label, status)) in chunks.into_iter().enumerate() {
            if i > 0 {
                texts.push((SEPARATOR.to_owned(), FontWeight::NORMAL, foreground));
            }
            let text = if compact { format!("{compact_label}{value}") } else { format!("{value} {label}") };
            texts.push((text, FontWeight::NORMAL, status_color(Some(status), theme)));
        }
        let width: f32 = texts
            .iter()
            .map(|(text, ..)| f32::from(jolt_ui::text_metrics::java_string_width(text, &font, theme.ui_font_size, window)))
            .sum();
        // Right-aligned in the space the amend toolbar leaves, inside the panel's 12 pixel inset
        // and the component's 1 pixel border; clipped by that space when it is too narrow.
        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(1. + STATUS_TOOLBAR_WIDTH))
                .right(px(12.))
                .overflow_hidden()
                .child(
                    fragments(texts, window, cx)
                        .absolute()
                        .right(px(1.))
                        .w(px(width))
                        .h(metrics.line_height())
                        .top(metrics.top_for_baseline(baseline))
                        .line_height(metrics.line_height()),
                )
                .into_any_element(),
        )
    }

    fn render_commit_panel(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let legend = self.render_legend(window, cx);
        let theme = cx.theme();
        let font = gpui::font(theme.ui_font_family.clone());
        let link_width = f32::from(jolt_ui::text_metrics::java_string_width(AMEND_LINK, &font, theme.ui_font_size, window));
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
            // The status row: the amend option, the message history and the legend.
            .child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(STATUS_HEIGHT))
                    // `CommitStatusPanel`'s 1 pixel inset and the toolbar's 7.
                    .pl(px(1. + 7.))
                    .pt(px(2.))
                    .flex()
                    .items_center()
                    // The check box and the link each with a 4 pixel right inset.
                    .child(div().h(px(24.)).flex().items_center().child(amend))
                    .child(
                        // `AmendCommitModeDropDownLink`: 1 pixel borders, the arrow 1 pixel after
                        // the text.
                        div()
                            .ml(px(4.))
                            .mr(px(4.))
                            .px(px(1.))
                            .flex()
                            .items_center()
                            .text_color(amend_link)
                            .child(div().flex_none().w(px(link_width)).whitespace_nowrap().child(AMEND_LINK))
                            .child(div().ml(px(1.)).child(icon(general::CHEVRON_DOWN))),
                    )
                    .child(
                        div()
                            .w(px(BUTTON_WIDTH))
                            .h(px(BUTTON_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ActionButton::new("message-history", "expui/general/history.svg")),
                    )
                    .children(legend),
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
        let focused = self.focus_handle.contains_focused(window, cx);
        let empty = if self.staging { self.stage.nodes.is_empty() } else { self.status.changes.is_empty() && self.status.unversioned.is_empty() };
        let info = window_theme::info_foreground(theme);
        let mut row_elements = Vec::new();
        if self.staging {
            let nodes = std::mem::take(&mut self.stage.nodes);
            let expanded = |id: &NodeId| self.stage.expanded.contains(id);
            let rows: Vec<(&stage_tree::Node, usize)> = stage_tree::rows(&nodes, &expanded);
            for (index, (node, depth)) in rows.into_iter().enumerate() {
                row_elements.push(self.render_stage_row(node, depth, index, focused, window, cx));
            }
            self.stage.nodes = nodes;
        } else {
            for (index, (node, depth)) in self.rows().into_iter().enumerate() {
                row_elements.push(self.render_row(node, depth, index, focused, window, cx));
            }
        }
        let commit_panel = self.render_commit_panel(window, cx);
        let toolbar = if self.staging { self.render_stage_toolbar(cx) } else { self.render_toolbar(cx) };
        let theme = cx.theme();
        let empty_text: SharedString = match &self.error {
            Some(error) => error.clone(),
            None if self.repository.is_none() => "No version control".into(),
            // `stage.default.status`.
            None if self.staging => "Nothing to commit, working tree is clean".into(),
            None => "No changes".into(),
        };
        let changes = div()
            .id("changes-tree")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(if self.staging { 4. } else { TREE_TOP }))
            .when(empty, |tree| tree.flex().items_center().justify_center().text_color(info).child(empty_text))
            .children(row_elements);
        let proportion = if self.staging { STAGE_PROPORTION } else { PROPORTION };
        let divider = theme.color_or("OnePixelDivider.background", 0x26282C);
        let this = cx.weak_entity();
        div()
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            // The size at layout, for the commit legend and the splitter.
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        this.update(cx, |view, cx| {
                            if (view.width, view.height) != (width, height) {
                                (view.width, view.height) = (width, height);
                                cx.notify();
                            }
                        })
                        .ok();
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            // The splitter (`Splitter.doLayout`): the toolbar and the tree take the proportion of
            // the height less the divider, rounded, and the commit panel the rest.
            .map(|view| {
                let first = div().min_h_0().flex().flex_col().child(toolbar).child(changes);
                let second = div().min_h_0().child(commit_panel);
                let (first, second) = if self.height > 0. {
                    let size = (proportion * (self.height - 1.)).round().max(0.);
                    (first.flex_none().h(px(size)), second.flex_1())
                } else {
                    (first.flex_basis(px(0.)).flex_grow(proportion).flex_shrink(1.), second.flex_basis(px(0.)).flex_grow(1. - proportion).flex_shrink(1.))
                };
                view.child(first).child(div().flex_none().h(px(1.)).bg(divider)).child(second)
            })
    }
}

/// Text fragments as `SimpleColoredComponent` draws them: each where the one before ends, by its
/// width with integer metrics.
fn fragments(texts: Vec<(String, FontWeight, Hsla)>, window: &Window, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let mut x = 0.;
    let mut row = div().relative().h_full();
    for (text, weight, color) in texts.into_iter().filter(|(text, ..)| !text.is_empty()) {
        let font = gpui::Font { weight, ..gpui::font(theme.ui_font_family.clone()) };
        let width = f32::from(jolt_ui::text_metrics::java_string_width(&text, &font, theme.ui_font_size, window));
        row = row.child(div().absolute().top_0().left(px(x)).whitespace_nowrap().font_weight(weight).text_color(color).child(text));
        x += width;
    }
    row
}

/// The amend link's text for amending the last commit (`dropdown.link.amend`).
const AMEND_LINK: &str = "last commit";

/// `CommitLegendComponent`'s separator.
const SEPARATOR: &str = "   ";

/// `"%,d"`: a count with thousands separators.
fn format_int(count: usize) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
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
