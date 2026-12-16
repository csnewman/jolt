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
use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone as _};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, Entity, FocusHandle, ScrollHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, point, px,
};
use jolt_git::{Commit, Ref, RefKind, Repository};
use jolt_ui::current_theme::{tree, window as window_theme};
use jolt_ui::search_field::{self, SearchFieldWithExtension};
use jolt_ui::splitter::Splitter;
use jolt_ui::icons::{general, nodes};
use jolt_ui::{ActionButton, ActiveTheme, FontMetrics, icon};

use jolt_ui::action_toolbar::ActionToolbar;
use jolt_ui::colored_text::{ColoredCell, Fragment};
use jolt_ui::tree::{CellState, Tree, TreeLayout, TreeNode, TreeRow};

use crate::log_graph::{self, Row as GraphRow};
use crate::commit_details;
use crate::stage_tree::{self, NodeId};

/// `VcsLogGraphTable`'s row height for the 13 pixel font, and the graph's unaligned lane width
/// and text gap from `PaintParameters`' 22 pixel rows (see [`GraphMetrics`] for the painted
/// sizes).
const ROW_HEIGHT: f32 = 26.;
const ELEMENT_WIDTH: f32 = 16. * ROW_HEIGHT / 22.;
const GRAPH_TEXT_GAP: f32 = 2. * ROW_HEIGHT / 22.;
/// The text inset of a cell: `SimpleColoredComponent`'s 1 pixel border and 2 pixel ipad.
const CELL_INSET: f32 = 3.;
/// `VcsLogUiUtil.getHorizontalTextPadding`: those on both sides.
const CELL_PADDING: f32 = 6.;
/// `VcsLogNewUiCellWrapper.INSETS`: the selection's inset from the row's outer sides.
const SELECTION_INSET: f32 = 4.;
/// `VcsLogNewUiCellWrapper.additionalGap`: the room the New UI adds to the outer columns.
const ADDITIONAL_GAP: f32 = 8.;
/// `VcsLogGraphTable.MAX_ROWS_TO_CALC_WIDTH` and `MAX_DEFAULT_DYNAMIC_COLUMN_WIDTH`.
const MAX_ROWS_TO_CALC_WIDTH: usize = 1000;
const MAX_DYNAMIC_COLUMN_WIDTH: f32 = 300.;
/// `DateFormatUtil`'s times take the narrow no-break space that the locale data puts before the
/// day period ("10:51\u{202F}am").
pub(crate) const TIME_FORMAT: &str = "%-I:%M\u{202F}%P";
/// The branches panel's toolbar strip: a vertical toolbar's width.
const STRIP_WIDTH: f32 = jolt_ui::action_toolbar::VERTICAL_WIDTH;
/// The splitters' default proportions: the branches beside the log
/// (`BranchesInGitLogUiFactoryProvider`, "vcs.branch.view.splitter.proportion"), the table beside
/// the details and the changes over the commit details (`MainFrame`, `CHANGES_SPLITTER_PROPORTION`
/// and `DETAILS_SPLITTER_PROPORTION`).
const BRANCHES_PROPORTION: f32 = 0.3;
const CHANGES_PROPORTION: f32 = 0.7;
const DETAILS_PROPORTION: f32 = 0.7;
/// The log toolbar's row, under which the table's 1 pixel border runs.
const TOOLBAR_ROW_HEIGHT: f32 = search_field::HEIGHT;
/// `Vcs.Log.TextFilterSettings`: regex and case matching, as buttons in the field.
const TEXT_FILTER_OPTIONS: [(&str, &str); 2] = [("log-regex", "expui/inline/regex.svg"), ("log-match-case", "expui/inline/matchCase.svg")];
/// A filter component's insets, and the gap before its arrow (`FilterComponent`).
const FILTER_INSET: f32 = 4.;
const FILTER_ARROW_GAP: f32 = 3.;
/// `AutoLayoutStrategy.calcMinimumSize`: the expand icon inside the toolbar's insets.
const MIN_TOOLBAR_WIDTH: f32 = 16. + 2. * jolt_ui::action_toolbar::INSET_X;

/// A commit's reference label (`GitRefManager.groupForTable` in the default compact view, tag
/// names hidden): the group's name, empty for tags, and the colors of its tags, one per type of
/// reference, twice for a type with several (`SimpleRefGroup.getColors`).
struct RefLabel {
    name: String,
    colors: Vec<RefColor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefColor {
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
}

impl RefColor {
    /// `GitRefManager`'s colors.
    pub(crate) fn color(self, theme: &jolt_ui::Theme) -> Hsla {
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
    /// The commits table's focus, which colors its selection as focused.
    table_focus: FocusHandle,
    table_scroll: ScrollHandle,
    /// The selected commit's details, once read (`CommitDetailsListPanel`).
    details: Option<commit_details::Details>,
    details_refs: commit_details::RefsState,
    details_scroll: ScrollHandle,
    details_scrollbar: Entity<jolt_ui::scrollbar::Scrollbar>,
    /// The details pane's width at the last layout, which its text wraps to.
    details_width: std::rc::Rc<std::cell::Cell<f32>>,
    /// The selected commit's changes, once read, grouped as the changes tree shows them.
    selected_changes: Option<Vec<stage_tree::Node>>,
    error: Option<SharedString>,
    root_name: String,
    /// The project's folder in the repository, for the changes' module node.
    module: PathBuf,
    /// The branches tree (`BranchesTreeComponent`), each node's icon and text.
    branches_tree: Entity<Tree<String>>,
    branch_cells: HashMap<String, (Option<&'static str>, String)>,
    /// The selected commit's changes (`VcsLogChangesBrowser`'s tree).
    changes_tree: Entity<Tree<NodeId>>,
}

impl GitLogView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let root_name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let repository = Repository::discover(&root);
        let module = repository.as_ref().and_then(|repository| root.strip_prefix(repository.root()).ok()).map(Path::to_path_buf).unwrap_or_default();
        let view = cx.weak_entity();
        // The branches panel's tree, a pixel below its search field.
        let branches_layout = TreeLayout::with_insets(cx, 12., 5., 4.);
        let branches_tree = cx.new(|cx| {
            let view = view.clone();
            let renderer = move |row: &TreeRow<String>, state: CellState, _: &mut Window, cx: &mut App| {
                let Some(view) = view.upgrade() else { return div().into_any_element() };
                let foreground = tree::foreground(cx.theme());
                let cell = ColoredCell::new(state.row_height);
                match view.read(cx).branch_cells.get(&row.id) {
                    Some((Some(path), text)) => cell.icon(*path).append(Fragment::new(text.clone(), foreground)).into_any_element(),
                    Some((None, text)) => cell.append(Fragment::new(text.clone(), foreground)).into_any_element(),
                    None => div().into_any_element(),
                }
            };
            // `TreeHoverListener` and `SmartExpander`, as `BranchesTreeComponent` installs them.
            Tree::new(branches_layout, renderer, cx).hover_painting(true).smart_expander(true)
        });
        // The changes browser's tree (`ChangesTree`, the theme's tree insets) in its scroll pane,
        // which keeps a pixel at its top.
        let changes_layout = TreeLayout::from_theme(cx);
        let changes_tree = cx.new(|cx| {
            let view = view.clone();
            let renderer = move |row: &TreeRow<NodeId>, state: CellState, _: &mut Window, cx: &mut App| {
                let Some(view) = view.upgrade() else { return div().into_any_element() };
                let view = view.read(cx);
                let Some(node) = view.selected_changes.as_deref().and_then(|nodes| stage_tree::find(nodes, &row.id)) else {
                    return div().into_any_element();
                };
                // A commit's files may be gone: their icons are by name, plain text when unknown.
                let file_icon = |path: &Path| {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let icon_path = crate::project_view::file_icon(&name);
                    if icon_path == jolt_ui::icons::file_types::ANY_TYPE { jolt_ui::icons::file_types::TEXT } else { icon_path }
                };
                stage_tree::node_cell(node, file_icon, state.row_height, cx.theme()).into_any_element()
            };
            let mut tree = Tree::new(changes_layout, renderer, cx);
            tree.set_empty_text(Some("Select commit to view changes".into()), cx);
            tree
        });
        let details_scroll = ScrollHandle::new();
        let mut view = Self {
            root_name,
            module,
            branches_tree,
            branch_cells: HashMap::new(),
            changes_tree,
            selected_changes: None,
            repository,
            commits: Vec::new(),
            refs: Vec::new(),
            head: None,
            current_branch: None,
            me: None,
            graph: Vec::new(),
            lanes: 1,
            on_current_branch: HashSet::new(),
            selected: None,
            table_focus: cx.focus_handle(),
            table_scroll: ScrollHandle::new(),
            details: None,
            details_refs: commit_details::RefsState::default(),
            details_scrollbar: jolt_ui::scrollbar::for_handle(&details_scroll, cx),
            details_scroll,
            details_width: std::rc::Rc::default(),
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
                        this.rebuild_branches(cx);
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
        let key = |r: &Ref| commit_details::LabelKey {
            name: r.name.clone(),
            kind: r.kind,
            head: false,
            current: self.current_branch.as_deref() == Some(r.name.as_str()),
        };
        refs.sort_by(|a, b| commit_details::labels_cmp(&key(a), &key(b)));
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
        self.changes_tree.update(cx, |tree, cx| {
            tree.set_roots(Vec::new(), cx);
            tree.set_empty_text(None, cx);
        });
        cx.notify();
        let (Some(repository), Some(commit)) = (self.repository.clone(), self.commits.get(row)) else { return };
        let hash = commit.hash.clone();
        self.details = None;
        let details_repository = repository.clone();
        let details_hash = hash.clone();
        let details_task = cx.background_spawn(async move { details_repository.commit_details(&details_hash) });
        cx.spawn(async move |this, cx| {
            let Ok(git) = details_task.await else { return };
            this.update(cx, |this, cx| {
                if this.selected == Some(row) {
                    let details = this.details_for(row, git);
                    this.details_refs.set_refs(&details.branches, &details.tags);
                    this.details = Some(details);
                    this.details_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        let task = cx.background_spawn(async move { repository.commit_changes(&hash) });
        cx.spawn(async move |this, cx| {
            let changes = task.await.unwrap_or_default();
            this.update(cx, |this, cx| {
                if this.selected == Some(row) {
                    let nodes = stage_tree::commit_changes(&changes, &this.module, &this.root_name);
                    let roots = stage_tree::tree_nodes(&nodes);
                    this.selected_changes = Some(nodes);
                    this.changes_tree.update(cx, |tree, cx| {
                        tree.set_roots(roots, cx);
                        tree.expand_all(cx);
                    });
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// What the details show of the commit in `row`: its references, branch types and tags apart,
    /// in the labels' order, and the branches that contain it.
    fn details_for(&self, row: usize, git: jolt_git::CommitDetails) -> commit_details::Details {
        let commit = &self.commits[row];
        let key = |r: &Ref| commit_details::LabelKey {
            name: r.name.clone(),
            kind: r.kind,
            head: false,
            current: self.current_branch.as_deref() == Some(r.name.as_str()),
        };
        let mut branches: Vec<commit_details::LabelKey> =
            self.refs.iter().filter(|r| r.target == commit.hash && r.kind != RefKind::Tag).map(key).collect();
        if self.head.as_deref() == Some(commit.hash.as_str()) {
            branches.push(commit_details::LabelKey { name: "HEAD".into(), kind: RefKind::LocalBranch, head: true, current: false });
        }
        branches.sort_by(commit_details::labels_cmp);
        let mut tags: Vec<commit_details::LabelKey> =
            self.refs.iter().filter(|r| r.target == commit.hash && r.kind == RefKind::Tag).map(key).collect();
        tags.sort_by(commit_details::labels_cmp);
        let details_ref = |label: &commit_details::LabelKey| commit_details::DetailsRef {
            name: label.name.clone(),
            color: if label.head {
                RefColor::Head
            } else {
                match label.kind {
                    RefKind::LocalBranch => RefColor::LocalBranch,
                    RefKind::RemoteBranch => RefColor::RemoteBranch,
                    RefKind::Tag => RefColor::Tag,
                }
            },
        };
        commit_details::Details {
            hash: commit.hash.clone(),
            author: commit.author.clone(),
            author_email: commit.author_email.clone(),
            author_time: commit.author_time,
            git,
            branches: branches.iter().map(details_ref).collect(),
            tags: tags.iter().map(details_ref).collect(),
            containing: Some(self.containing_branches(row)),
        }
    }

    /// `ContainingBranchesGetter.GraphTask`: the branch references (the head, local and remote
    /// branches) whose commits reach the commit in `row`, in the labels' order.
    fn containing_branches(&self, row: usize) -> Vec<String> {
        let rows: HashMap<&str, usize> = self.commits.iter().enumerate().map(|(row, commit)| (commit.hash.as_str(), row)).collect();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); self.commits.len()];
        for (child, commit) in self.commits.iter().enumerate() {
            for parent in &commit.parents {
                if let Some(&parent) = rows.get(parent.as_str()) {
                    children[parent].push(child);
                }
            }
        }
        let mut reached = vec![false; self.commits.len()];
        let mut stack = vec![row];
        while let Some(next) = stack.pop() {
            if std::mem::replace(&mut reached[next], true) {
                continue;
            }
            stack.extend(children[next].iter().copied());
        }
        let reaches = |hash: &str| rows.get(hash).is_some_and(|&row| reached[row]);
        let mut branches: Vec<commit_details::LabelKey> = self
            .refs
            .iter()
            .filter(|r| r.kind != RefKind::Tag && reaches(&r.target))
            .map(|r| commit_details::LabelKey {
                name: r.name.clone(),
                kind: r.kind,
                head: false,
                current: self.current_branch.as_deref() == Some(r.name.as_str()),
            })
            .collect();
        if self.head.as_deref().is_some_and(reaches) {
            branches.push(commit_details::LabelKey { name: "HEAD".into(), kind: RefKind::LocalBranch, head: true, current: false });
        }
        branches.sort_by(commit_details::labels_cmp);
        branches.into_iter().map(|branch| branch.name).collect()
    }

    /// The branches panel's toolbar (`BranchesInGitLogUiFactoryProvider`: Hide Branches, then
    /// `BranchesDashboardTreeComponent.createActionGroup`), a vertical toolbar whose overflow hides
    /// behind the expand icon at its bottom. The branch actions wait for a selected branch, and
    /// Fetch for a remote.
    fn render_strip(&self) -> AnyElement {
        let toolbar = ActionToolbar::new("log-branches-toolbar")
            .vertical()
            .button(ActionButton::new("Git.Log.Hide.Branches", "expui/general/chevronLeft.svg"))
            .separator()
            .button(ActionButton::new("Git.New.Branch.In.Log", general::ADD).disabled(true))
            .button(ActionButton::new("Git.Delete.Branch", "expui/general/delete.svg").disabled(true))
            .button(ActionButton::new("Git.Compare.With.Current", "expui/vcs/diff.svg").disabled(true))
            .button(ActionButton::new("Git.Show.My.Branches", "expui/general/search.svg"))
            .button(ActionButton::new("Git.Fetch", "expui/vcs/fetch.svg").disabled(self.refs.iter().all(|r| r.kind != RefKind::RemoteBranch)))
            .button(ActionButton::new("Git.Toggle.Favorite", "expui/nodes/star.svg").disabled(true))
            .button(ActionButton::new("Git.Log.Branches.Navigate.Log.To.Selected.Branch", general::LOCATE).disabled(true))
            .separator()
            .button(ActionButton::new("Git.Log.Branches.Settings", "expui/general/settings.svg").dropdown(true))
            .button(ActionButton::new("ExpandAll", "expui/general/expandAll.svg"))
            .button(ActionButton::new("CollapseAll", "expui/general/collapseAll.svg"));
        div().flex_none().w(px(STRIP_WIDTH)).h_full().flex().flex_col().child(toolbar).into_any_element()
    }

    /// The branches tree's structure (`BranchesTreeModel`): the current branch's node, then the
    /// local branches, the remote ones and the tags, branch names split into folders at `/`. The
    /// tree starts expanded.
    fn rebuild_branches(&mut self, cx: &mut Context<Self>) {
        let mut cells: HashMap<String, (Option<&'static str>, String)> = HashMap::new();
        let mut roots = Vec::new();
        cells.insert("HEAD".into(), (None, "HEAD (Current Branch)".into()));
        roots.push(TreeNode::leaf("HEAD".to_string()));
        let groups = [("Local", RefKind::LocalBranch), ("Remote", RefKind::RemoteBranch), ("Tags", RefKind::Tag)];
        for (title, kind) in groups {
            let names: Vec<&str> = self.refs.iter().filter(|r| r.kind == kind).map(|r| r.name.as_str()).collect();
            if names.is_empty() {
                continue;
            }
            // Folders before branches, each sorted (`BranchTreeNodeComparator`).
            let mut folders: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut leaves: Vec<&str> = Vec::new();
            for name in names {
                match name.split_once('/') {
                    Some((folder, rest)) if kind != RefKind::Tag => folders.entry(folder.to_owned()).or_default().push(rest.to_owned()),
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
            let leaf = |name: &str, text: String, cells: &mut HashMap<String, (Option<&'static str>, String)>| {
                let id = format!("{title}/{name}");
                cells.insert(id.clone(), (Some(leaf_icon(name)), text));
                TreeNode::leaf(id)
            };
            // Favorites first (`BranchTreeNodeComparator`), then folders, then the other names.
            leaves.sort();
            let (favorites, others): (Vec<&str>, Vec<&str>) = leaves.into_iter().partition(|name| favorite(name));
            let mut children: Vec<TreeNode<String>> = favorites.iter().map(|name| leaf(name, (*name).to_owned(), &mut cells)).collect();
            for (folder, names) in folders {
                let id = format!("{title}/{folder}");
                cells.insert(id.clone(), (Some(nodes::FOLDER), folder.clone()));
                let kids = names.into_iter().map(|child| leaf(&format!("{folder}/{child}"), child, &mut cells)).collect();
                children.push(TreeNode::branch(id, kids));
            }
            children.extend(others.iter().map(|name| leaf(name, (*name).to_owned(), &mut cells)));
            cells.insert(title.into(), (None, title.into()));
            roots.push(TreeNode::branch(title.to_string(), children));
        }
        self.branch_cells = cells;
        self.branches_tree.update(cx, |tree, cx| {
            let first = tree.roots().is_empty();
            tree.set_roots(roots, cx);
            if first {
                tree.expand_all(cx);
            }
        });
    }

    fn render_branches(&self) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            // The search field (`BranchesTreeSearchField`).
            .child(div().flex_none().h(px(search_field::HEIGHT)).child(SearchFieldWithExtension::new("Branch or tag")))
            .child(div().flex_1().min_h_0().child(self.branches_tree.clone()))
            .into_any_element()
    }

    /// The log's toolbar (`VcsLogComponents.createActionsToolbar`), a `MigLayout` row of three:
    /// the text filter with its options, the filters and the log toolbar group (`AutoLayoutStrategy`,
    /// what does not fit behind the expand icon), and the right corner group at its own width. The
    /// first two give up equal amounts when the row is narrower than they want.
    fn render_filters(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let font_size = theme.ui_font_size;

        // `SearchFieldWithExtension`: the search field (shrinking first) and the text filter's
        // options at its right end.
        let options = TEXT_FILTER_OPTIONS.len() as f32 * jolt_ui::action_toolbar::BUTTON_WIDTH;
        let text_filter_width = search_field::preferred_width(options, window, cx);
        let text_filter = div()
            .flex_shrink(1. / text_filter_width)
            .flex_basis(px(text_filter_width))
            .min_w(px(2. * search_field::BORDER_INSET + 2. * search_field::CONTENT_INSET + options))
            .h(px(TOOLBAR_ROW_HEIGHT))
            .child(
                SearchFieldWithExtension::new("Text or hash").history(true).extension(div().flex().children(
                    TEXT_FILTER_OPTIONS.iter().map(|(id, icon_path)| {
                        div().w(px(jolt_ui::action_toolbar::BUTTON_WIDTH)).flex().justify_center().child(ActionButton::new(*id, *icon_path))
                    }),
                )),
            );

        // The filters (`VcsLogPopupComponent`s): their name, 3 pixels, the arrow, 4 around.
        // The toolbar is as tall as its tallest item, a filter, and its insets.
        let filter_height = filter_component_height(cx);
        let main_height = filter_height.max(jolt_ui::action_toolbar::BUTTON_HEIGHT) + 2. * jolt_ui::action_toolbar::INSET_Y;
        let mut toolbar = ActionToolbar::new("log-filters").height(main_height);
        for name in ["Branch", "User", "Date", "Paths"] {
            let text = f32::from(jolt_ui::text_metrics::java_string_width(name, &font, font_size, window));
            let width = FILTER_INSET + text + FILTER_ARROW_GAP + 16. + FILTER_INSET;
            toolbar = toolbar.custom(width, move |_, cx| filter_component(name, cx));
        }
        let main_width = 2. * jolt_ui::action_toolbar::INSET_X + toolbar_items_width(&["Branch", "User", "Date", "Paths"], &font, font_size, window)
            + jolt_ui::action_toolbar::BUTTON_WIDTH;
        // `VcsCherryPickAction`: with commits selected that Git can pick.
        let toolbar = toolbar.button(ActionButton::new("log-cherry-pick", "new/cherryPick.svg").disabled(self.selected.is_none()));

        // `Vcs.Log.Toolbar.RightCorner` (Resume Indexing shows only while indexing is paused).
        let mut corner = ActionToolbar::new("log-corner");
        for entry in jolt_ui::popup_menu::ActionGroups::entries("Vcs.Log.Toolbar.RightCorner", cx) {
            let jolt_ui::popup_menu::MenuEntry::Item(item) = entry else { continue };
            if item.id == "Vcs.Log.ResumeIndexing" {
                continue;
            }
            let jolt_ui::popup_menu::MenuIcon::Path(path) = item.icon.clone() else { continue };
            let button = ActionButton::new(SharedString::from(format!("log-{}", item.id)), path)
                .dropdown(item.submenu.is_some())
                                // `VcsCherryPickAction`: with commits selected.
                .disabled(item.id == "Vcs.CherryPick" && self.selected.is_none());
            corner = corner.button(button);
        }

        div()
            .flex_none()
            .h(px(TOOLBAR_ROW_HEIGHT))
            .flex()
            .overflow_hidden()
            // `MigLayout`'s "center": each part centered in the row's height, a half pixel rounded
            // down the row.
            .child(text_filter)
            .child(
                div()
                    .mt(px(mig_center(TOOLBAR_ROW_HEIGHT, main_height)))
                    .flex_shrink(1. / main_width)
                    .flex_basis(px(main_width))
                    .min_w(px(MIN_TOOLBAR_WIDTH))
                    .child(toolbar),
            )
            .child(div().flex_1())
            .child(div().mt(px(mig_center(TOOLBAR_ROW_HEIGHT, jolt_ui::action_toolbar::HEIGHT))).flex_none().child(corner))
            .into_any_element()
    }

    /// The author and date columns' widths (`VcsLogGraphTable.getColumnWidthFromData`): each the
    /// widest of its first rows' texts with a "*" after it (`VcsLogStringCellRenderer`), plus the
    /// cell's padding; the date column, the last, also takes the New UI's gap
    /// (`VcsLogNewUiTableCellRenderer.getAdjustedWidth`). The table measures them once, as the
    /// first rows arrive and before `VcsLogCommitsHighlighter.update` turns on the current user's
    /// bold, so in the plain style.
    fn column_widths(&self, now: &chrono::DateTime<Local>, window: &Window, cx: &App) -> (f32, f32) {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let width = |text: &str| f32::from(jolt_ui::text_metrics::java_string_width(&format!("{text}*"), &font, size, window));
        let rows = || self.commits.iter().take(MAX_ROWS_TO_CALC_WIDTH);
        let author = rows().filter(|commit| !commit.author.is_empty()).map(|commit| width(&commit.author)).fold(0., f32::max);
        let date = rows().map(|commit| width(&pretty_date(commit.author_time, now))).fold(0., f32::max);
        (
            (author + CELL_PADDING).min(MAX_DYNAMIC_COLUMN_WIDTH),
            (date + CELL_PADDING + ADDITIONAL_GAP).min(MAX_DYNAMIC_COLUMN_WIDTH),
        )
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
        // `VcsLogGraphTable.getSelectionBackground`: focused or not.
        let selection = if self.table_focus.is_focused(window) {
            theme.color_chain(&["VersionControl.Log.Commit.selectionBackground", "List.selectionBackground"], 0x2E436E)
        } else {
            theme.color_chain(&["VersionControl.Log.Commit.selectionInactiveBackground", "List.selectionInactiveBackground"], 0x393B40)
        };
        let hovered = theme.color_opt("VersionControl.Log.Commit.hoveredBackground");
        // `VcsLogNewUiCellWrapper`: the selection, and the hover, as one rounded rectangle across
        // the row, `INSETS` in from its outer columns' outer sides, its arc the popup selection's.
        let selection_radius = px(theme.int("Popup.Selection.arc", 8) as f32 / 2.);
        // `DefaultColorGenerator`: the theme's saturation and brightness, as floats.
        let saturation = theme.float("VersionControl.Log.Graph.saturation", 0.4).clamp(0., 1.);
        let brightness = theme.float("VersionControl.Log.Graph.brightness", 0.65).clamp(0., 1.);
        // `GraphCommitCellUtil.getGraphWidth`: the lanes' and the gap's widths, each truncated.
        let text_x = ADDITIONAL_GAP + (self.lanes as f32 * ELEMENT_WIDTH).floor() + GRAPH_TEXT_GAP.floor();
        let now = Local::now();
        let (author_width, date_width) = self.column_widths(&now, window, cx);
        let rows: Vec<AnyElement> = self
            .commits
            .iter()
            .enumerate()
            .map(|(index, commit)| {
                let graph = self.graph.get(index).cloned();
                let is_head = self.head.as_deref() == Some(commit.hash.as_str());
                let row_foreground = if commit.parents.len() > 1 { merge_foreground } else { foreground };
                let label = self.ref_label(&commit.hash);
                let selected = self.selected == Some(index);
                let background = self.on_current_branch.contains(&index).then_some(current_branch);
                let unselected_background = background.unwrap_or(table_background);
                let row_background = if selected { selection } else { unselected_background };
                let hover = hovered_background(hovered, unselected_background);
                let group = SharedString::from(format!("log-row-{index}"));
                let is_me = self.me.as_deref() == Some(commit.author.as_str());
                let date = pretty_date(commit.author_time, &now);
                div()
                    .id(("log-row", index))
                    .group(group.clone())
                    .relative()
                    .h(px(ROW_HEIGHT))
                    .w_full()
                    .flex()
                    .when_some(background, |row, color| row.bg(color))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(SELECTION_INSET))
                            .right(px(SELECTION_INSET))
                            .rounded(selection_radius)
                            .when(selected, |d| d.bg(selection))
                            .when(!selected, |d| d.group_hover(group.clone(), move |s| s.bg(hover))),
                    )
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
                                    .left(px(ADDITIONAL_GAP))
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
                            .children(label.map(|label| render_label(label, row_background, window, cx))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(author_width))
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
                        div().flex_none().w(px(date_width)).h_full().relative().child(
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
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        window.focus(&this.table_focus, cx);
                        this.select(index, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        // `VcsLogUiUtil.installScrollingAndProgress`: a `ScrollableContentBorder` along the top,
        // its line showing only while the table is scrolled.
        let scrolled = self.table_scroll.offset().y < px(0.);
        div()
            .id("log-table")
            .track_focus(&self.table_focus)
            .track_scroll(&self.table_scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(if scrolled { theme.color_or("Borders.color", 0x323232) } else { gpui::transparent_black() })
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }

    /// The commit details (`CommitDetailsListPanel`): the panel in a scroll pane, wrapped to the
    /// pane's width less a legacy scroll bar's, or the empty text with no commit selected.
    fn render_commit_details(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let info = window_theme::info_foreground(theme);
        let measured = self.details_width.clone();
        let measure = canvas(
            move |bounds, window, _| {
                if measured.get() != f32::from(bounds.size.width) {
                    measured.set(f32::from(bounds.size.width));
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let Some(details) = &self.details else {
            let empty = self.selected.is_none().then_some("Commit details");
            return div().relative().size_full().flex().items_center().justify_center().text_color(info).children(empty).child(measure).into_any_element();
        };
        let width = self.details_width.get();
        let (panel, height) = commit_details::render(details, &self.details_refs, width, window, cx);
        let overflows = self.details_scroll.max_offset().y > px(0.);
        let room = if overflows && self.details_scrollbar.read(cx).takes_space(cx) { f32::from(jolt_ui::scrollbar::THICKNESS) } else { 0. };
        let (panel, _) = if room > 0. { commit_details::render(details, &self.details_refs, width - room, window, cx) } else { (panel, height) };
        let content = div().id("log-commit-details").size_full().overflow_y_scroll().track_scroll(&self.details_scroll).child(panel);
        jolt_ui::scrollbar::vertical_pane(content, &self.details_scroll, &self.details_scrollbar, cx).size_full().child(measure).into_any_element()
    }

    fn render_details(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let changes = self.changes_tree.clone();
        // The changes browser's toolbars (`TreeActionsToolbarPanel`, 36 pixels tall): diff, revert,
        // the file's history and view options, then expand and collapse at the right.
        // Diff shows the selected changes, or all of them with none selected
        // (`ChangesBrowserBase.canShowDiff`); revert acts on the selected ones, and the history on
        // a single selected file (`TabbedShowHistoryForRevisionAction`); expand and collapse need a
        // tree with rows (`DefaultTreeExpander.isEnabled`).
        let changes_view = cx.weak_entity();
        let expand = changes_view.clone();
        let (has_rows, change_selected) = {
            let tree = self.changes_tree.read(cx);
            (!tree.rows().is_empty(), matches!(tree.selected(), Some(NodeId::File(..))))
        };
        let has_changes = self.selected_changes.as_ref().is_some_and(|nodes| !nodes.is_empty());
        let toolbar = ActionToolbar::new("log-changes-toolbar")
            .height(36.)
            .button(ActionButton::new("log-diff", "expui/vcs/diff.svg").disabled(!(change_selected || has_changes)))
            .button(ActionButton::new("log-revert", "expui/vcs/revert.svg").disabled(!change_selected))
            .button(ActionButton::new("log-history", "expui/general/history.svg").disabled(!change_selected))
            // `ChangesBrowser.ViewOptions`, a popup group: its button has the dropdown mark.
            .button(ActionButton::new("log-view-options", "expui/general/show.svg").dropdown(true))
            .spacer()
            .button(ActionButton::new("log-expand", general::EXPAND_ALL).disabled(!has_rows).on_click(move |_, _, cx| {
                expand.update(cx, |this, cx| this.changes_tree.update(cx, |tree, cx| tree.expand_all(cx))).ok();
            }))
            .button(ActionButton::new("log-collapse", general::COLLAPSE_ALL).disabled(!has_rows).on_click(move |_, _, cx| {
                changes_view.update(cx, |this, cx| this.changes_tree.update(cx, |tree, cx| tree.collapse_all(cx))).ok();
            }));
        let browser = div().size_full().flex().flex_col().child(toolbar).child(div().flex_1().min_h_0().pt(px(1.)).child(changes));
        Splitter::new(
            "log-details-splitter",
            true,
            DETAILS_PROPORTION,
            browser,
                self.render_commit_details(window, cx),
        )
        .into_any_element()
    }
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
        let branches = self.render_branches();
        let filters = self.render_filters(window, cx);
        let table = self.render_table(window, cx);
        let details = self.render_details(window, cx);
        // The strip, then the branches (their panel's own line at the left, `SideBorder.LEFT`)
        // split from the log, whose table is split from the details.
        let branches = div().size_full().flex().child(div().flex_none().w(px(1.)).h_full().bg(divider)).child(div().flex_1().min_w_0().child(branches));
        let log = div().size_full().flex().flex_col().child(filters).child(table);
        let main = Splitter::new("log-changes-splitter", false, CHANGES_PROPORTION, log, details);
        div()
            .size_full()
            .flex()
            .child(strip)
            .child(div().flex_1().min_w_0().h_full().child(Splitter::new("log-branches-splitter", false, BRANCHES_PROPORTION, branches, main)))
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
pub(crate) fn label_icon_width(size: f32, count: usize) -> f32 {
    let scale = size / 6.25;
    ((6.25 + 2. * (count.max(1) - 1) as f32) * scale).round()
}

/// `LabelIcon.paintTagsForNewUi`: the tags from the last color to the first, each one further
/// right, a background colored tag cutting the outline between two, the front one with a dot.
pub(crate) fn paint_label_icon(origin: gpui::Point<Pixels>, size: f32, colors: &[Hsla], background: Hsla, window: &mut Window) {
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
/// filled with the background and drawn in the tag's color, with an optional dot. `LabelIcon`
/// paints with `STROKE_NORMALIZE` (`GraphicsUtil.setupAAPainting`), under which Java2D moves an
/// antialiased path's points to a quarter past the pixel they round to, and a curve's control
/// points with the ends they lead from and to.
fn paint_tag(origin: gpui::Point<Pixels>, offset: f32, dot: bool, background: Hsla, color: Hsla, size: f32, window: &mut Window) {
    let s = size / 16.;
    let normalize = |v: f32| (v + 0.25).floor() + 0.25;
    let (ox, oy) = (f32::from(origin.x), f32::from(origin.y));
    let point_at = |x: f32, y: f32| (ox + x * s + offset, oy + y * s);
    // The outline: a start, then lines and curves (two control points and an end).
    enum Segment {
        Line(f32, f32),
        Curve([f32; 6]),
    }
    let start = (13.4495, 7.5001);
    let segments = [
        Segment::Line(7.01028, 13.9394),
        Segment::Curve([6.81502, 14.1347, 6.49843, 14.1347, 6.30317, 13.9394]),
        Segment::Line(2.06053, 9.69679),
        Segment::Curve([1.86527, 9.50152, 1.86527, 9.18494, 2.06053, 8.98968]),
        Segment::Line(8.49978, 2.55035),
        Segment::Curve([8.61106, 2.43907, 8.76824, 2.38667, 8.92404, 2.40893]),
        Segment::Line(12.6363, 2.93926),
        Segment::Curve([12.8563, 2.97069, 13.0292, 3.14354, 13.0606, 3.36352]),
        Segment::Line(13.5909, 7.07584),
        Segment::Curve([13.6132, 7.23163, 13.5608, 7.38882, 13.4495, 7.5001]),
    ];
    let outline = |mut path: gpui::PathBuilder| {
        let to = |(x, y): (f32, f32)| point(px(x), px(y));
        let (sx, sy) = point_at(start.0, start.1);
        let (mut adjust_x, mut adjust_y) = (normalize(sx) - sx, normalize(sy) - sy);
        path.move_to(to((sx + adjust_x, sy + adjust_y)));
        for segment in &segments {
            match segment {
                Segment::Line(x, y) => {
                    let (x, y) = point_at(*x, *y);
                    (adjust_x, adjust_y) = (normalize(x) - x, normalize(y) - y);
                    path.line_to(to((x + adjust_x, y + adjust_y)));
                }
                Segment::Curve([x1, y1, x2, y2, x3, y3]) => {
                    let (c1x, c1y) = point_at(*x1, *y1);
                    let (c2x, c2y) = point_at(*x2, *y2);
                    let (ex, ey) = point_at(*x3, *y3);
                    let first = (c1x + adjust_x, c1y + adjust_y);
                    (adjust_x, adjust_y) = (normalize(ex) - ex, normalize(ey) - ey);
                    path.cubic_bezier_to(to((ex + adjust_x, ey + adjust_y)), to(first), to((c2x + adjust_x, c2y + adjust_y)));
                }
            }
        }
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

/// `VcsLogGraphTable.getHoveredBackgroundColor`: the theme's hovered background, an opaque one as
/// it is, else its color mixed with the row's by its alpha (`ColorUtil.mix`).
fn hovered_background(hovered: Option<Hsla>, background: Hsla) -> Hsla {
    let Some(hovered) = hovered else { return background };
    if hovered.a >= 1. {
        return hovered;
    }
    let (from, to) = (hovered.to_rgb(), background.to_rgb());
    let balance = hovered.a;
    let mix = |a: f32, b: f32| a + (b - a) * balance;
    gpui::Rgba { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b), a: 1. }.into()
}

/// `DateFormatUtil.formatPrettyDateTime`: moments or minutes ago, today or yesterday with the
/// time, else the date and time.
fn pretty_date(time: i64, now: &chrono::DateTime<Local>) -> String {
    let Some(date) = Local.timestamp_opt(time, 0).single() else { return String::new() };
    let elapsed = now.timestamp() - time;
    let clock = date.format(TIME_FORMAT).to_string();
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

/// The filters' widths together (`FilterComponent`: insets, name, gap, arrow).
fn toolbar_items_width(names: &[&str], font: &gpui::Font, size: Pixels, window: &Window) -> f32 {
    names
        .iter()
        .map(|name| FILTER_INSET + f32::from(jolt_ui::text_metrics::java_string_width(name, font, size, window)) + FILTER_ARROW_GAP + 16. + FILTER_INSET)
        .sum()
}

/// The offset `MigLayout`'s "center" gives a part `height` tall in a row `row` tall: the room
/// halved, a half pixel rounded down.
fn mig_center(row: f32, height: f32) -> f32 {
    ((row - height) / 2. + 0.5).floor()
}

/// A filter's height (`FilterComponent`): the label's, the font's height, and the insets.
fn filter_component_height(cx: &App) -> f32 {
    let theme = cx.theme();
    FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx).height as f32 + 2. * FILTER_INSET
}

/// A filter of the log (`VcsLogPopupComponent`): its name, then the arrow that opens its popup.
/// With no value set the name is in the info color, in the label color under the mouse
/// (`FilterComponent.setForeground`).
fn filter_component(name: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
    let hovered = theme.color_or("Label.foreground", 0xD1D3D9);
    div()
        .id(SharedString::from(format!("log-filter-{name}")))
        .text_color(theme.color_or("Label.infoForeground", 0x868A91))
        .hover(move |style| style.text_color(hovered))
        .h(px(filter_component_height(cx)))
        .p(px(FILTER_INSET))
        .flex()
        .items_center()
        .child(
            div()
                .h(px(metrics.height as f32))
                .line_height(px(metrics.height as f32))
                .whitespace_nowrap()
                .child(name),
        )
        .child(div().w(px(FILTER_ARROW_GAP)))
        .child(icon(general::CHEVRON_DOWN))
        .into_any_element()
}
