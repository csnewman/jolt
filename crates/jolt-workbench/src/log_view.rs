// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/frame/MainFrame.kt
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/table/VcsLogGraphTable.java
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/render/GraphCommitCellRenderer.kt
// - platform/vcs-log/impl/src/com/intellij/vcs/log/paint/SimpleGraphCellPainter.kt
// - platform/vcs-log/impl/shared/src/com/intellij/vcs/log/paint/PaintParameters.java
// - platform/util/src/com/intellij/util/text/DateFormatUtil.java (formatPrettyDateTime)
// - plugins/git4idea/backend/src/ui/branch/dashboard/BranchesTreeModel.kt
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/render/LabelPainter.java
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/render/LabelIcon.java
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/render/TagPainter.kt
// - platform/vcs-log/impl/src/com/intellij/vcs/log/impl/SimpleRefGroup.kt
// - plugins/git4idea/backend/src/log/GitRefManager.kt (groupForTable)
// - platform/vcs-log/impl/src/com/intellij/vcs/log/ui/highlighters/MergeCommitsHighlighter.java

//! The Git tool window's Log tab (`MainFrame`): the branches at the left, the commits with their
//! graph in the middle, and the selected commit's changes and details at the right.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use chrono::{Local, TimeZone as _};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, point, px,
};
use jolt_git::{Commit, Ref, RefKind, Repository};
use jolt_ui::current_theme::{tree, window as window_theme};
use jolt_ui::icons::{general, nodes};
use jolt_ui::{ActionButton, ActiveTheme, FontMetrics, icon};

use crate::log_graph::{self, Row as GraphRow};

/// `VcsLogGraphTable`'s row height for the 13 pixel font, and the graph's unaligned lane width
/// and text gap from `PaintParameters`' 22 pixel rows (see [`GraphMetrics`] for the painted
/// sizes).
const ROW_HEIGHT: f32 = 26.;
const ELEMENT_WIDTH: f32 = 16. * ROW_HEIGHT / 22.;
const GRAPH_TEXT_GAP: f32 = 2. * ROW_HEIGHT / 22.;
/// The graph's left offset in the subject column, as measured on the reference build.
const GRAPH_X: f32 = 8.;
/// The author and date columns' widths, and the text inset of a cell.
const AUTHOR_WIDTH: f32 = 129.;
const DATE_WIDTH: f32 = 151.;
const CELL_INSET: f32 = 3.;
/// The parts' widths: the toolbar strip, the branches (the splitter's 384 pixel part less its
/// line at the left), the details.
const STRIP_WIDTH: f32 = 38.;
const BRANCHES_WIDTH: f32 = 383.;
const DETAILS_WIDTH: f32 = 268.;
/// The filter bar above the table.
const FILTER_HEIGHT: f32 = 37.;

/// A commit's reference label (`GitRefManager.groupForTable` in the default compact view, tag
/// names hidden): the group's name, empty for tags, and the colors of its tags, one per type of
/// reference, twice for a type with several (`SimpleRefGroup.getColors`).
struct RefLabel {
    name: String,
    colors: Vec<RefColor>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefColor {
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
}

impl RefColor {
    /// `GitRefManager`'s colors.
    fn color(self, theme: &jolt_ui::Theme) -> Hsla {
        match self {
            RefColor::Head => theme.color_or("VersionControl.GitLog.headIconColor", 0xF5D273),
            RefColor::LocalBranch => theme.color_or("VersionControl.GitLog.localBranchIconColor", 0x5FAD65),
            RefColor::RemoteBranch => theme.color_or("VersionControl.GitLog.remoteBranchIconColor", 0xB589EC),
            RefColor::Tag => theme.color_or("VersionControl.GitLog.tagIconColor", 0x868A91),
        }
    }
}

pub struct GitLogView {
    repository: Option<Repository>,
    commits: Vec<Commit>,
    refs: Vec<Ref>,
    head: Option<String>,
    current_branch: Option<String>,
    me: Option<String>,
    graph: Vec<GraphRow>,
    lanes: usize,
    /// The rows of the commits `HEAD` reaches (`CurrentBranchHighlighter`).
    on_current_branch: HashSet<usize>,
    selected: Option<usize>,
    /// The selected commit's changes, once read.
    selected_changes: Option<Vec<jolt_git::Change>>,
    collapsed: HashSet<String>,
    error: Option<SharedString>,
    root_name: String,
}

impl GitLogView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let root_name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let mut view = Self {
            root_name,
            selected_changes: None,
            repository: Repository::discover(&root),
            commits: Vec::new(),
            refs: Vec::new(),
            head: None,
            current_branch: None,
            me: None,
            graph: Vec::new(),
            lanes: 1,
            on_current_branch: HashSet::new(),
            selected: None,
            collapsed: HashSet::new(),
            error: None,
        };
        view.refresh(cx);
        view
    }

    /// Reads the log again, off the main thread.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(repository) = self.repository.clone() else { return };
        let task = cx.background_spawn(async move {
            let commits = repository.log(1000)?;
            let refs = repository.refs()?;
            Ok::<_, jolt_git::Error>((commits, refs, repository.head(), repository.current_branch(), repository.user_name()))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((commits, refs, head, branch, me)) => {
                        this.commits = commits;
                        this.refs = refs;
                        this.head = head;
                        this.current_branch = branch;
                        this.me = me;
                        this.build_graph();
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

    /// The references of a commit, in the order the log shows them: the current branch, other
    /// local branches, remote branches, then tags.
    /// The label of a commit's references (`groupForTable` with `SimpleRefGroup.buildGroups`,
    /// compact): one group named after the current branch, or else the first reference when it
    /// is a branch, holding them all with `HEAD` first.
    fn ref_label(&self, hash: &str) -> Option<RefLabel> {
        let refs = self.refs_of(hash);
        let head = self.head.as_deref() == Some(hash);
        if refs.is_empty() && !head {
            return None;
        }
        let name = match refs.first() {
            Some(first) if first.kind != RefKind::Tag => first.name.clone(),
            _ => String::new(),
        };
        let mut types: Vec<RefColor> = Vec::new();
        if head {
            types.push(RefColor::Head);
        }
        types.extend(refs.iter().map(|r| match r.kind {
            RefKind::LocalBranch => RefColor::LocalBranch,
            RefKind::RemoteBranch => RefColor::RemoteBranch,
            RefKind::Tag => RefColor::Tag,
        }));
        let mut colors = Vec::new();
        let mut seen: Vec<RefColor> = Vec::new();
        for color in &types {
            if seen.contains(color) {
                continue;
            }
            seen.push(*color);
            colors.push(*color);
            if types.iter().filter(|other| *other == color).count() > 1 {
                colors.push(*color);
            }
        }
        Some(RefLabel { name, colors })
    }

    fn refs_of(&self, hash: &str) -> Vec<&Ref> {
        let mut refs: Vec<&Ref> = self.refs.iter().filter(|r| r.target == hash).collect();
        refs.sort_by_key(|r| (self.current_branch.as_deref() != Some(r.name.as_str()) || r.kind != RefKind::LocalBranch, r.kind, r.name.clone()));
        refs
    }

    fn build_graph(&mut self) {
        let rows: HashMap<&str, usize> = self.commits.iter().enumerate().map(|(row, commit)| (commit.hash.as_str(), row)).collect();
        let parents: Vec<Vec<usize>> = self
            .commits
            .iter()
            .map(|commit| commit.parents.iter().filter_map(|parent| rows.get(parent.as_str()).copied()).collect())
            .collect();
        // The heads by importance: HEAD, then the branches and tags (`getBranchLayoutComparator`).
        let mut heads: Vec<usize> = self.head.as_deref().and_then(|hash| rows.get(hash).copied()).into_iter().collect();
        let mut refs: Vec<&Ref> = self.refs.iter().collect();
        refs.sort_by_key(|r| (r.kind, r.name.clone()));
        for r in refs {
            if let Some(&row) = rows.get(r.target.as_str())
                && !heads.contains(&row)
            {
                heads.push(row);
            }
        }
        let head_refs: HashMap<usize, String> = self
            .commits
            .iter()
            .enumerate()
            .filter_map(|(row, commit)| self.refs_of(&commit.hash).first().map(|r| (row, r.name.clone())))
            .collect();
        self.graph = log_graph::layout(&parents, &heads, |row| head_refs.get(&row).cloned());
        self.lanes = self
            .graph
            .iter()
            .map(|row| row.edges.iter().map(|e| e.from.max(e.to)).max().unwrap_or(0).max(row.node) + 1)
            .max()
            .unwrap_or(1);
        // The commits HEAD reaches.
        self.on_current_branch.clear();
        let mut stack: Vec<usize> = self.head.as_deref().and_then(|hash| rows.get(hash).copied()).into_iter().collect();
        while let Some(row) = stack.pop() {
            if self.on_current_branch.insert(row) {
                stack.extend(&parents[row]);
            }
        }
    }

    /// Selects a commit and reads its changes (`VcsLogChangesBrowser`).
    fn select(&mut self, row: usize, cx: &mut Context<Self>) {
        self.selected = Some(row);
        self.selected_changes = None;
        cx.notify();
        let (Some(repository), Some(commit)) = (self.repository.clone(), self.commits.get(row)) else { return };
        let hash = commit.hash.clone();
        let task = cx.background_spawn(async move { repository.commit_changes(&hash) });
        cx.spawn(async move |this, cx| {
            let changes = task.await.unwrap_or_default();
            this.update(cx, |this, cx| {
                if this.selected == Some(row) {
                    this.selected_changes = Some(changes);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The changes as `ChangesTree` groups them by directory under the project's node: each
    /// row's depth, icon, name, color and grey suffix.
    fn change_rows(&self, changes: &[jolt_git::Change], cx: &App) -> Vec<(usize, &'static str, String, Hsla, String)> {
        let theme = cx.theme();
        let foreground = tree::foreground(theme);
        let mut rows = vec![(1, nodes::MODULE, self.root_name.clone(), foreground, format!(" \u{2009}{} \u{2009}{}", files_count(changes.len()), self.root_name))];
        // Directories, each with the files directly in it, sorted.
        let mut directories: BTreeMap<String, Vec<&jolt_git::Change>> = BTreeMap::new();
        for change in changes {
            let parent = change.path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            directories.entry(parent).or_default().push(change);
        }
        for (directory, files) in directories {
            let depth = if directory.is_empty() {
                2
            } else {
                rows.push((2, nodes::FOLDER, directory.clone(), foreground, format!(" \u{2009}{}", files_count(files.len()))));
                3
            };
            let mut files = files;
            files.sort_by_key(|change| change.path.file_name().map(|n| n.to_string_lossy().to_lowercase()));
            for change in files {
                let name = change.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let icon_path = crate::project_view::file_icon(&name);
                let icon_path = if icon_path == jolt_ui::icons::file_types::ANY_TYPE { jolt_ui::icons::file_types::TEXT } else { icon_path };
                rows.push((depth, icon_path, name, crate::commit_view::status_color(Some(change.status), theme), String::new()));
            }
        }
        rows
    }

    fn render_strip(&self) -> AnyElement {
        let button = |id: &'static str, path: &'static str| {
            div().w(px(26.)).h(px(24.)).flex().items_center().justify_center().child(ActionButton::new(id, path))
        };
        div()
            .flex_none()
            .w(px(STRIP_WIDTH))
            .h_full()
            .pt(px(5.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .child(button("log-hide-branches", "expui/general/chevronLeft.svg"))
            .child(button("log-new-branch", general::ADD))
            .child(button("log-delete-branch", "expui/general/delete.svg"))
            .child(button("log-update", "expui/vcs/update.svg"))
            .child(button("log-fetch", "expui/vcs/fetch.svg"))
            .child(button("log-search", "expui/general/search.svg"))
            .into_any_element()
    }

    /// The branches tree (`BranchesTreeModel`): the current branch's node, then the local
    /// branches, the remote ones and the tags, branch names split into folders at `/`.
    fn render_branches(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(24);
        let foreground = tree::foreground(theme);
        let info = window_theme::info_foreground(theme);
        let ring = theme.color_or("Component.borderColor", 0x40434A);
        let mut rows: Vec<(usize, Option<&'static str>, Option<bool>, String)> = Vec::new();
        rows.push((1, None, None, "HEAD (Current Branch)".into()));
        let groups = [("Local", RefKind::LocalBranch), ("Remote", RefKind::RemoteBranch), ("Tags", RefKind::Tag)];
        for (title, kind) in groups {
            let names: Vec<&str> = self.refs.iter().filter(|r| r.kind == kind).map(|r| r.name.as_str()).collect();
            if names.is_empty() {
                continue;
            }
            let expanded = !self.collapsed.contains(title);
            rows.push((1, None, Some(expanded), title.into()));
            if !expanded {
                continue;
            }
            // Folders before branches, each sorted (`BranchTreeNodeComparator`).
            let mut tree: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut leaves: Vec<&str> = Vec::new();
            for name in names {
                match name.split_once('/') {
                    Some((folder, rest)) if kind != RefKind::Tag => tree.entry(folder.to_owned()).or_default().push(rest.to_owned()),
                    _ => leaves.push(name),
                }
            }
            // `GitBranchesTreeIconProvider.forRef`: the current branch (a favorite, as `main` and
            // `master` are by default), favorites, tags, then other branches.
            let favorite = |name: &str| kind == RefKind::LocalBranch && matches!(name, "main" | "master");
            let leaf_icon = |name: &str| {
                let current = kind == RefKind::LocalBranch && self.current_branch.as_deref() == Some(name);
                match kind {
                    _ if current && favorite(name) => "new/currentBranchFavoriteLabel.svg",
                    _ if current => "new/currentBranchLabel.svg",
                    _ if favorite(name) => "expui/nodes/star.svg",
                    RefKind::Tag => "new/branchLabel.svg",
                    _ => "expui/general/vcs.svg",
                }
            };
            // Favorites first (`BranchTreeNodeComparator`), then folders, then the other names.
            leaves.sort();
            let (favorites, others): (Vec<&str>, Vec<&str>) = leaves.into_iter().partition(|name| favorite(name));
            for leaf in favorites {
                rows.push((2, Some(leaf_icon(leaf)), None, leaf.to_owned()));
            }
            for (folder, children) in tree {
                rows.push((2, Some(nodes::FOLDER), Some(true), folder.clone()));
                for child in children {
                    let full = format!("{folder}/{child}");
                    rows.push((3, Some(leaf_icon(&full)), None, child));
                }
            }
            for leaf in others {
                rows.push((2, Some(leaf_icon(leaf)), None, leaf.to_owned()));
            }
        }

        let elements: Vec<AnyElement> = rows
            .into_iter()
            .enumerate()
            .map(|(index, (depth, node_icon, expanded, name))| {
                let indent = 18. * (depth as f32 - 1.);
                let text_x = if node_icon.is_some() { 53. + indent } else { 34. + indent };
                let toggle = name.clone();
                div()
                    .id(("branch-row", index))
                    .relative()
                    .h(px(24.))
                    .children(expanded.map(|expanded| {
                        let path = if expanded { general::CHEVRON_DOWN } else { general::CHEVRON_RIGHT };
                        div().absolute().left(px(12. + indent)).top(px(4.)).child(icon(path))
                    }))
                    .children(node_icon.map(|path| div().absolute().left(px(34. + indent)).top(px(4.)).child(icon(path))))
                    .child(
                        div()
                            .absolute()
                            .left(px(text_x))
                            .top(metrics.top_for_baseline(baseline))
                            .line_height(metrics.line_height())
                            .whitespace_nowrap()
                            .text_color(foreground)
                            .child(name),
                    )
                    .when(expanded.is_some(), |row| {
                        row.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if !this.collapsed.remove(&toggle) {
                                this.collapsed.insert(toggle.clone());
                            }
                            cx.notify();
                        }))
                    })
                    .into_any_element()
            })
            .collect();
        div()
            .flex_none()
            .w(px(BRANCHES_WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .child(
                // The search field (`BranchesTreeSearchField`).
                div().flex_none().h(px(36.)).pt(px(4.)).px(px(4.)).child(
                    div()
                        .relative()
                        .h(px(28.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(ring)
                        .child(div().absolute().left(px(8.)).top(px(5.)).child(icon("expui/general/search.svg")))
                        .child(
                            div()
                                .absolute()
                                .left(px(31.))
                                .top(metrics.top_for_baseline(metrics.colored_component_baseline(26)))
                                .line_height(metrics.line_height())
                                .text_color(info)
                                .child("Branch or tag"),
                        ),
                ),
            )
            .child(div().id("branches-tree").flex_1().min_h_0().overflow_y_scroll().pt(px(5.)).children(elements))
            .into_any_element()
    }

    fn render_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let ring = theme.color_or("Component.borderColor", 0x40434A);
        let info = window_theme::info_foreground(theme);
        let foreground = tree::foreground(theme);
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let label = |text: &'static str| {
            div().flex().items_center().gap(px(2.)).text_color(foreground).child(text).child(icon(general::CHEVRON_DOWN))
        };
        div()
            .flex_none()
            .h(px(FILTER_HEIGHT))
            .pt(px(4.))
            .px(px(4.))
            .flex()
            .gap(px(14.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(203.))
                    .h(px(28.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(ring)
                    .child(div().absolute().left(px(8.)).top(px(5.)).child(icon("expui/general/search.svg")))
                    .child(
                        div()
                            .absolute()
                            .left(px(31.))
                            .top(metrics.top_for_baseline(metrics.colored_component_baseline(26)))
                            .line_height(metrics.line_height())
                            .text_color(info)
                            .child("Text or hash"),
                    ),
            )
            .child(div().h(px(28.)).flex().items_center().gap(px(14.)).child(label("Branch")).child(label("User")).child(label("Date")))
            .into_any_element()
    }

    fn render_table(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(ROW_HEIGHT as i32);
        let foreground = tree::foreground(theme);
        // `MergeCommitsHighlighter`: merge commits in the unmatched color, in every column.
        let merge_foreground = theme.color_or("VersionControl.Log.Commit.unmatchedForeground", 0x606060);
        let current_branch = theme.color_or("VersionControl.Log.Commit.currentBranchBackground", 0x1D2336);
        let table_background = jolt_ui::current_theme::tool_window::background(theme);
        let selection = theme.color_or("Table.selectionBackground", 0x2E436E);
        // `DefaultColorGenerator`: the theme's saturation and brightness, as floats.
        let saturation = theme.float("VersionControl.Log.Graph.saturation", 0.4).clamp(0., 1.);
        let brightness = theme.float("VersionControl.Log.Graph.brightness", 0.65).clamp(0., 1.);
        // `GraphCommitCellUtil.getGraphWidth`: the lanes' and the gap's widths, each truncated.
        let text_x = GRAPH_X + (self.lanes as f32 * ELEMENT_WIDTH).floor() + GRAPH_TEXT_GAP.floor();
        let now = Local::now();
        let rows: Vec<AnyElement> = self
            .commits
            .iter()
            .enumerate()
            .map(|(index, commit)| {
                let graph = self.graph.get(index).cloned();
                let is_head = self.head.as_deref() == Some(commit.hash.as_str());
                let row_foreground = if commit.parents.len() > 1 { merge_foreground } else { foreground };
                let label = self.ref_label(&commit.hash);
                let background = if self.selected == Some(index) {
                    Some(selection)
                } else if self.on_current_branch.contains(&index) {
                    Some(current_branch)
                } else {
                    None
                };
                let row_background = background.unwrap_or(table_background);
                let is_me = self.me.as_deref() == Some(commit.author.as_str());
                let date = pretty_date(commit.author_time, &now);
                div()
                    .id(("log-row", index))
                    .relative()
                    .h(px(ROW_HEIGHT))
                    .w_full()
                    .flex()
                    .when_some(background, |row, color| row.bg(color))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .children(graph.map(|graph| {
                                canvas(|_, _, _| {}, move |bounds, _, window, _| {
                                    paint_graph_row(&graph, is_head, bounds, row_background, saturation, brightness, window)
                                })
                                    .absolute()
                                    .left(px(GRAPH_X))
                                    .top_0()
                                    .w(px(ELEMENT_WIDTH * 8.))
                                    .h_full()
                            }))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(text_x))
                                    .right_0()
                                    .top(metrics.top_for_baseline(baseline))
                                    .line_height(metrics.line_height())
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(row_foreground)
                                    .child(commit.subject.clone()),
                            )
                            .children(label.map(|label| render_label(label, background.unwrap_or(table_background), window, cx))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(AUTHOR_WIDTH))
                            .h_full()
                            .relative()
                            .child(
                                div()
                                    .absolute()
                                    .left(px(CELL_INSET))
                                    .top(metrics.top_for_baseline(baseline))
                                    .line_height(metrics.line_height())
                                    .whitespace_nowrap()
                                    .text_color(row_foreground)
                                    .when(is_me, |text| text.font_weight(FontWeight::SEMIBOLD))
                                    .child(commit.author.clone()),
                            ),
                    )
                    .child(
                        div().flex_none().w(px(DATE_WIDTH)).h_full().relative().child(
                            div()
                                .absolute()
                                .left(px(CELL_INSET))
                                .top(metrics.top_for_baseline(baseline))
                                .line_height(metrics.line_height())
                                .whitespace_nowrap()
                                .text_color(row_foreground)
                                .child(date),
                        ),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select(index, cx)))
                    .into_any_element()
            })
            .collect();
        div().id("log-table").flex_1().min_h_0().overflow_y_scroll().children(rows).into_any_element()
    }

    fn render_details(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let info = window_theme::info_foreground(theme);
        let foreground = tree::foreground(theme);
        let link = theme.color_or("Link.activeForeground", 0x71A1FE);
        let divider = theme.color_or("OnePixelDivider.background", 0x26282C);
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(24);
        let selected = self.selected.and_then(|row| self.commits.get(row));
        let editor_font = theme.editor_font();
        let changes: AnyElement = match (&self.selected_changes, selected) {
            (Some(changes), Some(_)) => {
                let rows = self.change_rows(changes, cx);
                div()
                    .pt(px(7.))
                    .children(rows.into_iter().map(|(depth, icon_path, name, color, suffix)| {
                        let x = 34. + 19.5 * (depth as f32 - 1.);
                        div()
                            .relative()
                            .h(px(24.))
                            .when(depth < 3 && !suffix.is_empty(), |row| {
                                row.child(div().absolute().left(px(x - 15.)).top(px(4.)).child(icon(general::CHEVRON_DOWN)))
                            })
                            .child(div().absolute().left(px(x)).top(px(4.)).child(icon(icon_path)))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(x + 18.))
                                    .top(metrics.top_for_baseline(baseline))
                                    .line_height(metrics.line_height())
                                    .flex()
                                    .whitespace_nowrap()
                                    .child(div().text_color(color).child(name))
                                    .child(div().text_color(info).child(suffix)),
                            )
                    }))
                    .into_any_element()
            }
            (None, Some(_)) => div().into_any_element(),
            _ => div().size_full().flex().items_center().justify_center().text_color(info).child("Select commit to view changes").into_any_element(),
        };
        let button = |id: &'static str, path: &'static str| {
            div().w(px(26.)).h(px(24.)).flex().items_center().justify_center().child(ActionButton::new(id, path))
        };
        // The changes browser's toolbar (`VcsLogChangesBrowser`): diff, revert and view options,
        // then expand and collapse at the right.
        let toolbar = div()
            .flex_none()
            .h(px(34.))
            .px(px(7.))
            .py(px(5.))
            .flex()
            .child(button("log-diff", "expui/vcs/diff.svg"))
            .child(button("log-revert", "expui/vcs/revert.svg"))
            .child(button("log-view-options", "expui/general/show.svg"))
            .child(div().flex_1())
            .child(button("log-expand", general::EXPAND_ALL))
            .child(button("log-collapse", general::COLLAPSE_ALL));
        div()
            .flex_none()
            .w(px(DETAILS_WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(div().flex_1().min_h_0().child(changes))
            .child(div().flex_none().h(px(1.)).bg(divider))
            .child(
                div()
                    .flex_none()
                    .h(px(85.))
                    .px(px(14.))
                    .py(px(12.))
                    .flex()
                    .flex_col()
                    .text_color(info)
                    .when_some(selected, |details, commit| {
                        // `CommitDetailsPanel`: the message in the editor font, then the hash and
                        // the author with a link to the email and the date.
                        let date = Local.timestamp_opt(commit.author_time, 0).single().map(|d| d.format("%d/%m/%Y at %-I:%M %P").to_string()).unwrap_or_default();
                        details
                            .child(div().font(editor_font.clone()).font_weight(FontWeight::BOLD).text_color(foreground).child(commit.subject.clone()))
                            .child(div().mt(px(12.)).text_color(foreground).child(format!("{} {}", &commit.hash[..8.min(commit.hash.len())], commit.author)))
                            .child(div().flex().child(div().text_color(link).child(format!("<{}>", commit.author_email))).child(div().text_color(foreground).child(format!(" on {date}"))))
                    })
                    .when(selected.is_none(), |details| details.items_center().justify_center().child("Commit details")),
            )
            .into_any_element()
    }
}

/// `changes.nodetitle.changecount`.
fn files_count(count: usize) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

impl Render for GitLogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let divider = theme.color_or("OnePixelDivider.background", 0x26282C);
        let info = window_theme::info_foreground(theme);
        if self.repository.is_none() || self.error.is_some() {
            let text = self.error.clone().unwrap_or_else(|| "No commits".into());
            return div().size_full().flex().items_center().justify_center().text_color(info).child(text).into_any_element();
        }
        let strip = self.render_strip();
        let branches = self.render_branches(cx);
        let filters = self.render_filters(cx);
        let table = self.render_table(window, cx);
        let details = self.render_details(cx);
        div()
            .size_full()
            .flex()
            .child(strip)
            .child(div().flex_none().w(px(1.)).h_full().bg(divider))
            .child(branches)
            .child(div().flex_none().w(px(1.)).h_full().bg(divider))
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().child(filters).child(table))
            .child(div().flex_none().w(px(1.)).h_full().bg(divider))
            .child(details)
            .into_any_element()
    }
}

/// The label at the subject cell's right end (`LabelPainter.paint`, right-aligned): 4 pixels in,
/// the tags icon, a pixel, the name in the reference font (the label font a point smaller), and
/// 4 pixels, over the row's background so it covers the subject's end.
fn render_label(label: RefLabel, background: Hsla, window: &Window, cx: &App) -> AnyElement {
    const LEFT_PADDING: f32 = 4.;
    const RIGHT_PADDING: f32 = 4.;
    const ICON_TEXT_PADDING: f32 = 1.;
    let theme = cx.theme();
    let size = theme.ui_font_size - px(1.);
    let metrics = FontMetrics::new(&theme.ui_font_family, size, FontWeight::NORMAL, cx);
    // `calculatePresentation`: the icon is as tall as the font.
    let icon_size = metrics.height as f32;
    let icon_width = label_icon_width(icon_size, label.colors.len());
    let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
    let text_width = if label.name.is_empty() {
        0.
    } else {
        ICON_TEXT_PADDING + f32::from(jolt_ui::text_metrics::java_string_width(&label.name, &font, size, window))
    };
    let width = LEFT_PADDING + icon_width + text_width + RIGHT_PADDING;
    let colors: Vec<Hsla> = label.colors.iter().map(|color| color.color(theme)).collect();
    let foreground = theme.color_or("VersionControl.Log.Commit.Reference.foreground", 0x909090);
    let baseline = metrics.colored_component_baseline(ROW_HEIGHT as i32);
    let icon_y = ((ROW_HEIGHT - icon_size) / 2.).floor();
    div()
        .absolute()
        .top_0()
        .right_0()
        .w(px(width))
        .h_full()
        .bg(background)
        .child(
            canvas(|_, _, _| {}, move |bounds, _, window, _| {
                let origin = point(bounds.origin.x + px(LEFT_PADDING), bounds.origin.y + px(icon_y));
                paint_label_icon(origin, icon_size, &colors, background, window);
            })
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .when(!label.name.is_empty(), |label_div| {
            label_div.child(
                div()
                    .absolute()
                    .left(px(LEFT_PADDING + icon_width + ICON_TEXT_PADDING))
                    .top(metrics.top_for_baseline(baseline))
                    .line_height(metrics.line_height())
                    .text_size(size)
                    .whitespace_nowrap()
                    .text_color(foreground)
                    .child(label.name),
            )
        })
        .into_any_element()
}

/// `LabelIcon.getWidth`: a tag for the first color and 2 units (of 6.25 to the height) for each
/// more.
fn label_icon_width(size: f32, count: usize) -> f32 {
    let scale = size / 6.25;
    ((6.25 + 2. * (count.max(1) - 1) as f32) * scale).round()
}

/// `LabelIcon.paintTagsForNewUi`: the tags from the last color to the first, each one further
/// right, a background colored tag cutting the outline between two, the front one with a dot.
fn paint_label_icon(origin: gpui::Point<Pixels>, size: f32, colors: &[Hsla], background: Hsla, window: &mut Window) {
    let scale = size / 6.25;
    let count = colors.len();
    for i in 0..count {
        let color = colors[count - 1 - i];
        paint_tag(origin, scale * 2. * i as f32, i == count - 1, background, color, size, window);
        if i != count - 1 {
            let x0 = scale * 2. * i as f32 + 2. * scale - 2f32.sqrt();
            paint_tag(origin, x0, false, background, background, size, window);
        }
    }
}

/// `TagPainter.paintTag`: the tag outline of `expui/vcs/currentBranch.svg` scaled to `size`,
/// filled with the background and drawn in the tag's color, with an optional dot.
fn paint_tag(origin: gpui::Point<Pixels>, offset: f32, dot: bool, background: Hsla, color: Hsla, size: f32, window: &mut Window) {
    let s = size / 16.;
    let at = |x: f32, y: f32| point(origin.x + px(x * s + offset), origin.y + px(y * s));
    let outline = |mut path: gpui::PathBuilder| {
        path.move_to(at(13.4495, 7.5001));
        path.line_to(at(7.01028, 13.9394));
        path.cubic_bezier_to(at(6.30317, 13.9394), at(6.81502, 14.1347), at(6.49843, 14.1347));
        path.line_to(at(2.06053, 9.69679));
        path.cubic_bezier_to(at(2.06053, 8.98968), at(1.86527, 9.50152), at(1.86527, 9.18494));
        path.line_to(at(8.49978, 2.55035));
        path.cubic_bezier_to(at(8.92404, 2.40893), at(8.61106, 2.43907), at(8.76824, 2.38667));
        path.line_to(at(12.6363, 2.93926));
        path.cubic_bezier_to(at(13.0606, 3.36352), at(12.8563, 2.97069), at(13.0292, 3.14354));
        path.line_to(at(13.5909, 7.07584));
        path.cubic_bezier_to(at(13.4495, 7.5001), at(13.6132, 7.23163), at(13.5608, 7.38882));
        path.close();
        path.build()
    };
    if let Ok(path) = outline(gpui::PathBuilder::fill()) {
        window.paint_path(path, background);
    }
    if let Ok(path) = outline(gpui::PathBuilder::stroke(px(s))) {
        window.paint_path(path, color);
    }
    if dot {
        let (cx, cy, r) = (10.5 * s + offset, 5.5 * s, s);
        window.paint_quad(
            gpui::fill(Bounds::new(point(origin.x + px(cx - r), origin.y + px(cy - r)), gpui::size(px(2. * r), px(2. * r))), color)
                .corner_radii(px(r)),
        );
    }
}

/// `SimpleGraphCellPainter.MyPainter`'s sizes for a row: `PaintParameters`' values for the row
/// height, aligned to whole device pixels (`PaintUtil.alignToInt`, rounding down, odd where the
/// painter asks for it).
struct GraphMetrics {
    element_width: f32,
    element_center: f32,
    row_center: f32,
    line: f32,
    circle_diameter: f32,
    circle_radius: f32,
    /// `HeadNodePainter`: the outer circle and the rings' width.
    head_diameter: f32,
    head_radius: f32,
    head_delta: f32,
}

impl GraphMetrics {
    fn new(scale: f32) -> Self {
        let align = |value: f32, odd: bool| {
            let mut device = (value * scale).floor();
            if odd && device % 2. == 0. {
                device -= 1.;
            }
            device / scale
        };
        let scaled = |value: f32| value * ROW_HEIGHT / 22.;
        let circle_diameter = align(2. * scaled(4.), true);
        let head_diameter = align(2. * scaled(4. + 2.), true);
        Self {
            element_width: align(scaled(16.), true),
            element_center: align(scaled(16.) / 2., false),
            row_center: align(ROW_HEIGHT / 2., true),
            line: align(scaled(1.5), true).max(1. / scale),
            circle_diameter,
            circle_radius: align(circle_diameter / 2., false),
            head_diameter,
            head_radius: align(head_diameter / 2., false),
            head_delta: align(scaled(2.), false),
        }
    }
}

/// `SimpleGraphCellPainter`: the row's edge halves, then its node; the HEAD commit's node is
/// `HeadNodePainter`'s circle, ring of the row's background and dot.
fn paint_graph_row(
    row: &GraphRow,
    is_head: bool,
    bounds: Bounds<Pixels>,
    background: Hsla,
    saturation: f32,
    brightness: f32,
    window: &mut Window,
) {
    let scale = window.scale_factor();
    let m = GraphMetrics::new(scale);
    // Java2D's stroke normalization: a line an odd number of device pixels wide is moved half a
    // pixel, onto a whole column of pixels.
    let nudge = if (m.line * scale).round() as i32 % 2 == 1 { 0.5 / scale } else { 0. };
    let color = |id: i32| -> Hsla {
        let (r, g, b) = log_graph::color(id, saturation, brightness);
        gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32).into()
    };
    let left = f32::from(bounds.origin.x);
    let top = f32::from(bounds.origin.y);
    let x = |position: usize| left + m.element_width * position as f32 + m.element_center;
    let center = top + m.row_center;
    for edge in &row.edges {
        let (x1, y1) = (x(edge.from), center);
        let (x2, y2) = if edge.from == edge.to {
            (x1, if edge.down { top + ROW_HEIGHT } else { top })
        } else {
            // Slanted halves reach the other row's center, clipped by the row.
            (x(edge.to), if edge.down { center + ROW_HEIGHT } else { center - ROW_HEIGHT })
        };
        let mut path = gpui::PathBuilder::stroke(px(m.line));
        // Across only: the rows' clips meet at whole pixels, where Java2D's round caps join them.
        path.move_to(point(px(x1 + nudge), px(y1)));
        path.line_to(point(px(x2 + nudge), px(y2)));
        if let Ok(path) = path.build() {
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| window.paint_path(path, color(edge.color)));
        }
    }
    let node_color = color(row.node_color);
    let (cx, cy) = (x(row.node), center);
    let circle = |x: f32, y: f32, diameter: f32, color: Hsla, window: &mut Window| {
        window.paint_quad(
            gpui::fill(Bounds::new(point(px(x), px(y)), gpui::size(px(diameter), px(diameter))), color).corner_radii(px(diameter / 2.)),
        );
    };
    if is_head {
        let (mut x0, mut y0, mut diameter) = (cx - m.head_radius, cy - m.head_radius, m.head_diameter);
        circle(x0, y0, diameter, node_color, window);
        for fill in [background, node_color] {
            diameter -= 2. * m.head_delta;
            x0 += m.head_delta;
            y0 += m.head_delta;
            circle(x0, y0, diameter, fill, window);
        }
    } else {
        circle(cx - m.circle_radius, cy - m.circle_radius, m.circle_diameter, node_color, window);
    }
}

/// `DateFormatUtil.formatPrettyDateTime`: moments or minutes ago, today or yesterday with the
/// time, else the date and time.
fn pretty_date(time: i64, now: &chrono::DateTime<Local>) -> String {
    let Some(date) = Local.timestamp_opt(time, 0).single() else { return String::new() };
    let elapsed = now.timestamp() - time;
    let clock = date.format("%-I:%M %P").to_string();
    if (0..60).contains(&elapsed) {
        "Moments ago".into()
    } else if (60..3600).contains(&elapsed) {
        let minutes = elapsed / 60;
        format!("{minutes} {} ago", if minutes == 1 { "minute" } else { "minutes" })
    } else if date.date_naive() == now.date_naive() {
        format!("Today {clock}")
    } else if Some(date.date_naive()) == now.date_naive().pred_opt() {
        format!("Yesterday {clock}")
    } else {
        format!("{}, {clock}", date.format("%d/%m/%Y"))
    }
}
