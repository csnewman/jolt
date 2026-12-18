// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-api/src/com/intellij/ide/util/treeView/NodeRenderer.java (the node's text and location)
// - platform/editor-ui-api/src/com/intellij/ide/projectView/PresentationData.kt (the location prefix)
// - platform/platform-impl/src/com/intellij/openapi/fileTypes/impl/FileTypeManagerImpl.java (ignored names)
// - platform/lang-impl/src/com/intellij/ide/projectView/impl/AbstractProjectViewPane.java
// - platform/lang-impl/src/com/intellij/ide/projectView/actions/SelectFileAction.kt
// - platform/lang-impl/src/com/intellij/ide/projectView/actions/ExpandRecursivelyAction.kt
// - platform/platform-api/src/com/intellij/util/ui/tree/TreeUtil.java
// - platform/platform-api/src/com/intellij/ui/AutoScrollToSourceHandler.kt
// - platform/lang-impl/src/com/intellij/ide/projectView/impl/ProjectViewImpl.java

//! The Project tool window: a tree of the project's files.

mod options;
mod scope;
use scope::Model;
pub(crate) use scope::{Pane, Sort};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window};
use jolt_ui::ActiveTheme;
use jolt_ui::colored_text::{ColoredCell, Fragment};
use jolt_ui::current_theme::{tree as tree_theme, window};
use jolt_ui::icons::{file_types, nodes};
use jolt_ui::tree::{Tree, TreeEvent, TreeLayout, TreeNode};

/// Emitted when the user opens a file from the tree.
pub struct OpenFile(pub PathBuf);

pub struct SelectFile {
    pub path: PathBuf,
    pub preview: bool,
}
impl EventEmitter<SelectFile> for ProjectView {}

/// Emitted for a right click: the node it selected, if any, and where (`PopupHandler`).
pub struct ShowContextMenu {
    pub path: Option<PathBuf>,
    pub position: gpui::Point<gpui::Pixels>,
}

pub struct ProjectView {
    root: PathBuf,
    model: Model,
    states: HashMap<Pane, (HashSet<PathBuf>, Option<PathBuf>)>,
    follow: bool,
    single_files: bool,
    single_dirs: bool,
    last_active: Option<PathBuf>,
    tree: Entity<Tree<PathBuf>>,
    navigation: Option<gpui::Task<()>>,
    expansion: Option<gpui::Task<()>>,
}

impl EventEmitter<OpenFile> for ProjectView {}
impl EventEmitter<ShowContextMenu> for ProjectView {}

impl Focusable for ProjectView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.tree.focus_handle(cx)
    }
}

impl ProjectView {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // `PresentationData.getLocationPrefix`: a space and a thin space before the location.
        let location: gpui::SharedString = format!(" \u{2009}{}", display_location(&root)).into();
        let renderer = {
            let (root, location) = (root.clone(), location.clone());
            move |row: &jolt_ui::tree::TreeRow<PathBuf>, state: jolt_ui::tree::CellState, _: &mut Window, cx: &mut App| {
                project_cell(row, &root, &location, state.row_height, cx).into_any_element()
            }
        };
        let layout = TreeLayout::from_theme(cx);
        let tree = cx.new(|cx| {
            let mut tree = Tree::new(layout, renderer, cx);
            tree.cache_row_width();
            tree.set_search_text(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned());
            let root = root.clone();
            tree.set_cell_width(move |row, window, cx| project_cell(row, &root, &location, 0., cx).preferred_width(window, cx));
            tree
        });
        cx.subscribe_in(&tree, window, |this, _, request: &jolt_ui::tree::AutoScrollToSource<PathBuf>, window, cx| {
            this.navigation = None;
            if !this.single_files && !Self::preview_enabled(cx) {
                return;
            }
            let path = request.id.clone();
            if request.clicked {
                this.scroll_to_source(path, cx);
            } else {
                // AutoScrollToSourceHandler.getOrCreateAutoScrollAlarm, ide.autoscroll.to.source.delay.
                this.navigation = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                    this.update_in(cx, |this, window, cx| {
                        if this.focus_handle(cx).contains_focused(window, cx) && this.selected(cx) == Some(path.as_path()) {
                            this.scroll_to_source(path, cx);
                        }
                    })
                    .ok();
                }));
            }
        })
        .detach();
        cx.subscribe(&tree, |this, _, event: &TreeEvent<PathBuf>, cx| match event {
            // Folders load their children when they expand.
            TreeEvent::ExpansionChanged(_) => this.rebuild(cx),
            TreeEvent::Activated(path) => {
                this.navigation = None;
                cx.emit(OpenFile(path.clone()))
            }
            TreeEvent::ContextMenu { id, position } => cx.emit(ShowContextMenu { path: id.clone(), position: *position }),
            TreeEvent::SelectionChanged(_) => cx.notify(),
            TreeEvent::Opened(_) => {}
        })
        .detach();
        // Files take their status's color as version control refreshes (`FileStatusListener`).
        cx.observe_global::<crate::commit_view::FileStatuses>(|this, cx| {
            if this.pane() == Pane::Changed {
                this.changed_paths(cx);
                this.rebuild(cx)
            } else {
                this.tree.update(cx, |_, cx| cx.notify())
            }
        })
        .detach();
        let view = Self {
            root: root.clone(),
            tree,
            navigation: None,
            expansion: None,
            model: Model::read(&root),
            states: HashMap::new(),
            follow: false,
            single_files: false,
            single_dirs: false,
            last_active: None,
        };
        view.tree.update(cx, |tree, cx| {
            tree.expand_all_of([root.clone()], cx);
            tree.select(Some(root.clone()), cx);
        });
        let mut view = view;
        view.rebuild(cx);
        view
    }

    fn preview_enabled(cx: &App) -> bool {
        cx.try_global::<jolt_settings::PreviewTabs>().is_some_and(|v| v.0)
    }

    fn scroll_to_source(&self, path: PathBuf, cx: &mut Context<Self>) {
        let preview = Self::preview_enabled(cx);
        if (preview || self.single_files)
            && path.metadata().is_ok_and(|m| m.is_file() && m.len() <= jolt_editor::document::INTELLISENSE_LIMIT)
            && file_icon_for(&path) != file_types::ANY_TYPE
        {
            cx.emit(SelectFile { path, preview });
        }
    }

    /// Whether the tree is scrolled away from its top, which draws the header's bottom line.
    pub fn is_scrolled(&self, cx: &App) -> bool {
        self.tree.read(cx).is_scrolled()
    }

    /// Where a popup for the selection shows, in window coordinates.
    pub fn popup_location(&self, cx: &App) -> Option<gpui::Point<gpui::Pixels>> {
        self.tree.read(cx).popup_location()
    }

    pub fn selected<'a>(&self, cx: &'a App) -> Option<&'a Path> {
        self.tree.read(cx).selected().map(PathBuf::as_path)
    }

    pub fn pane(&self) -> Pane {
        self.model.pane
    }
    pub fn is_empty(&self, cx: &App) -> bool {
        self.tree.read(cx).rows().is_empty()
    }
    pub fn sort(&self) -> Sort {
        self.model.sort
    }
    pub fn folders_first(&self) -> bool {
        !self.model.mix_folders
    }
    pub fn show_excluded(&self) -> bool {
        !self.model.hide_excluded
    }
    fn changed_paths(&mut self, cx: &App) {
        let files = cx
            .try_global::<crate::commit_view::FileStatuses>()
            .into_iter()
            .flat_map(|s| s.0.iter())
            .filter(|(_, s)| s.is_some())
            .map(|(p, _)| p.clone());
        self.model.set_paths(&self.root, files);
    }

    fn tree_root(&self) -> PathBuf {
        if self.pane() == Pane::Scratches
            && let Some(config) = jolt_settings::config_dir()
        {
            return config.join("scratches");
        }
        self.root.clone()
    }
    pub fn switch(&mut self, pane: Pane, tabs: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.pane() == pane {
            return;
        }
        let tree = self.tree.read(cx);
        self.states.insert(self.pane(), (tree.expanded().clone(), tree.selected().cloned()));
        self.model.pane = pane;
        self.model.paths.clear();
        if pane == Pane::Open {
            self.model.set_paths(&self.root, tabs)
        }
        if pane == Pane::Changed {
            self.changed_paths(cx)
        }
        let root = self.tree_root();
        let (expanded, selection) = self.states.remove(&pane).unwrap_or_else(|| {
            let mut expanded = HashSet::from([root.clone()]);
            if matches!(pane, Pane::Open | Pane::Changed) {
                expanded.extend(self.model.paths.iter().filter(|p| p.is_dir()).cloned())
            }
            (expanded, Some(root))
        });
        self.tree.update(cx, |tree, cx| tree.set_expanded_set(expanded, cx));
        self.rebuild(cx);
        self.tree.update(cx, |tree, cx| {
            let selection =
                selection.filter(|p| tree.rows().iter().any(|r| r.id == *p)).or_else(|| tree.rows().first().map(|r| r.id.clone()));
            tree.select(selection, cx);
        });
        cx.notify();
    }
    pub fn editors_changed(&mut self, editors: &Entity<crate::editor_area::EditorArea>, cx: &mut Context<Self>) {
        if self.pane() == Pane::Open {
            let old = std::mem::take(&mut self.model.paths);
            self.model.set_paths(&self.root, editors.read(cx).tab_paths());
            if old != self.model.paths {
                let added = self.model.paths.difference(&old).filter(|p| p.is_dir()).cloned();
                self.tree.update(cx, |tree, cx| tree.expand_all_of(added, cx));
                self.rebuild(cx)
            }
        }
        let active = editors.read(cx).active_path().map(|p| self.root.join(p));
        if active != self.last_active {
            self.last_active = active.clone();
            if self.follow
                && let Some(path) = active
            {
                self.select(&path, cx)
            }
        }
    }

    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.expansion = None;
        self.tree.update(cx, |tree, cx| tree.collapse_to_top(cx));
        self.rebuild(cx);
    }

    /// DefaultTreeExpander.expandSelected and TreeUtil.promiseExpandRecursively
    /// visit the selected subtree on a background thread. Keep sibling state.
    pub fn expand_selected(&mut self, cx: &mut Context<Self>) {
        let Some(anchor) = self.selected(cx).map(Path::to_owned) else { return };
        if !anchor.is_dir() {
            return;
        }
        let mut expanded = self.tree.read(cx).expanded().clone();
        let root = self.tree_root();
        let model = self.model.clone();
        self.expansion = Some(cx.spawn(async move |this, cx| {
            let (expanded, roots) = cx
                .background_spawn(async move {
                    let roots = vec![build_node(root, true, &mut expanded, Some(&anchor), &model)];
                    (expanded, roots)
                })
                .await;
            this.update(cx, |this, cx| {
                this.tree.update(cx, |tree, cx| {
                    tree.set_expanded_set(expanded, cx);
                    tree.set_roots(roots, cx);
                });
            })
            .ok();
        }));
    }

    /// Reads the folders again and selects `path`, its folders expanded (`ProjectView.selectPsiElement`).
    pub fn select(&mut self, path: &Path, cx: &mut Context<Self>) {
        let root = self.tree_root();
        if !path.starts_with(&root) || !self.model.accepts(path, path.is_dir()) {
            return;
        }
        let folders: Vec<PathBuf> =
            path.ancestors().skip(1).take_while(|folder| folder.starts_with(&root)).map(Path::to_path_buf).collect();
        self.tree.update(cx, |tree, cx| tree.expand_all_of(folders, cx));
        self.rebuild(cx);
        self.tree.update(cx, |tree, cx| {
            tree.select(Some(path.to_path_buf()), cx);
            tree.reveal_selection(false)
        });
    }

    /// Reads the folders again (`ProjectView.refresh`).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }

    /// The tree's structure: the project's folder, and the children of the expanded folders.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.expansion = None;
        self.tree.update(cx, |tree, cx| {
            let root = self.tree_root();
            let empty = match self.pane() {
                Pane::Open | Pane::Changed => self.model.paths.is_empty(),
                Pane::Packages | Pane::Production | Pane::Tests => !self.model.accepts(&root, true),
                Pane::Scratches => !root.is_dir(),
                _ => false,
            };
            let roots = if empty { vec![] } else { vec![build_node(root, true, &mut tree.expanded().clone(), None, &self.model)] };
            tree.set_roots(roots, cx);
            tree.set_empty_text(empty.then(|| "Nothing to show".into()), cx);
        });
    }
}

fn build_node(path: PathBuf, dir: bool, expanded: &mut HashSet<PathBuf>, anchor: Option<&Path>, model: &Model) -> TreeNode<PathBuf> {
    if !dir {
        return TreeNode::leaf(path);
    }
    // Do not follow symlink cycles during recursive expansion. An explicit
    // selection of a symlink can still reveal its immediate contents.
    if let Some(a) = anchor
        && (path == a || path.starts_with(a) && !path.is_symlink())
    {
        expanded.insert(path.clone());
    }
    let children = if expanded.contains(&path) {
        model.children(&path).into_iter().map(|(p, d)| build_node(p, d, expanded, anchor, model)).collect()
    } else {
        vec![]
    };
    TreeNode::branch(path, children)
}

impl Render for ProjectView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.tree.clone()
    }
}

/// A row's cell (`ProjectViewNode` presentation): the project folder in bold with its location, a
/// folder or file with its icon, a changed file in its status's color.
fn project_cell(row: &jolt_ui::tree::TreeRow<PathBuf>, root: &Path, location: &gpui::SharedString, height: f32, cx: &App) -> ColoredCell {
    let theme = cx.theme();
    let foreground = tree_theme::foreground(theme);
    let is_root = row.id == root;
    let name = if is_root {
        root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| root.display().to_string())
    } else {
        row.id.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    };
    let node_icon = if is_root {
        nodes::MODULE
    } else if !row.leaf {
        nodes::FOLDER
    } else if height == 0. {
        // ColoredCell.preferred_width only needs icon presence. Sniff file
        // contents for painted rows, never while measuring the entire tree.
        file_types::ANY_TYPE
    } else {
        file_icon_for(&row.id)
    };
    let cell = ColoredCell::new(height).icon(node_icon);
    if is_root {
        cell.append(Fragment::bold(name, foreground)).append(Fragment::new(location.clone(), window::info_foreground(theme)))
    } else {
        // `ProjectViewNode.getFileStatus`: a file's name in its status's color; folders keep theirs
        // (`SHOW_DIRECTORIES_WITH_CHANGED_DESCENDANTS` is off).
        let color = match crate::commit_view::FileStatuses::of(&row.id, cx) {
            Some(status) if row.leaf => crate::commit_view::status_color(status, theme),
            _ => foreground,
        };
        cell.append(Fragment::new(name, color))
    }
}

/// File names IntelliJ hides by default (`FileTypeManagerImpl.DEFAULT_IGNORED`).
const IGNORED: &[&str] = &[
    "*.pyc",
    "*.pyo",
    "*.rbc",
    "*.yarb",
    "*~",
    ".DS_Store",
    ".git",
    ".hg",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".svn",
    "CVS",
    "__pycache__",
    "_svn",
    "vssver.scc",
    "vssver2.scc",
];

pub(crate) fn is_ignored(name: &str) -> bool {
    IGNORED.iter().any(|pattern| match pattern.strip_prefix('*') {
        Some(suffix) => name.ends_with(suffix),
        None => name == *pattern,
    })
}

/// The visible entries, before scope filtering and sorting.
fn list_dir(dir: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let entries: Vec<(PathBuf, bool)> = entries
        .filter_map(Result::ok)
        .filter(|entry| !is_ignored(&entry.file_name().to_string_lossy()))
        .map(|entry| {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false) || entry.path().is_dir();
            (entry.path(), is_dir)
        })
        .collect();
    entries
}

/// `~/Projects/jolt` style location for the root node.
fn display_location(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home.as_deref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(relative) => format!("~/{}", relative.display()),
        None => path.display().to_string(),
    }
}

/// The icon for a file name, by extension. A stand-in for file type detection.
/// A file's icon by its name and, for a name without a known type, its content
/// (`FileTypeManagerImpl` detects plain text in files of unknown type).
pub fn file_icon_for(path: &Path) -> &'static str {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let icon = file_icon(&name);
    if icon != file_types::ANY_TYPE {
        return icon;
    }
    let mut head = [0u8; 1024];
    let read = std::fs::File::open(path).and_then(|mut file| std::io::Read::read(&mut file, &mut head)).unwrap_or(0);
    // A character cut off at the end of the sample still counts as text.
    let utf8 = match std::str::from_utf8(&head[..read]) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none(),
    };
    if read > 0 && !head[..read].contains(&0) && utf8 { file_types::TEXT } else { icon }
}

pub fn file_icon(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let extension = lower.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    match (lower.as_str(), extension) {
        // Ignore files have the "ignored" file type; Cargo.lock is TOML.
        (".gitignore" | ".ignore" | ".dockerignore", _) => file_types::IGNORED,
        ("cargo.lock", _) | (_, "toml") => file_types::TOML,
        (_, "md") => file_types::MARKDOWN,
        (_, "json") => file_types::JSON,
        (_, "yml" | "yaml") => file_types::YAML,
        (_, "xml") => file_types::XML,
        (_, "sh" | "bash" | "zsh") => file_types::SHELL,
        (_, "html" | "htm") => file_types::HTML,
        (_, "css") => file_types::CSS,
        (_, "js" | "mjs") => file_types::JAVASCRIPT,
        (_, "ts" | "tsx") => file_types::TYPESCRIPT,
        (_, "java") => file_types::JAVA,
        (_, "properties") => file_types::PROPERTIES,
        (_, "png" | "jpg" | "jpeg" | "gif" | "svg" | "ico") => file_types::IMAGE,
        (_, "zip" | "jar" | "gz" | "tar") => file_types::ARCHIVE,
        (_, "txt" | "lock" | "") => file_types::TEXT,
        _ => file_types::ANY_TYPE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_only_selected_subtree() {
        let root = std::env::temp_dir().join(format!("jolt-expand-{}", std::process::id()));
        let selected = root.join("src");
        std::fs::create_dir_all(selected.join("nested")).unwrap();
        std::fs::create_dir(root.join("other")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, selected.join("cycle")).unwrap();
        let mut state = HashSet::from([root.clone()]);
        build_node(root.clone(), true, &mut state, Some(&selected), &Model::default());
        assert_eq!(state, HashSet::from([root.clone(), selected.clone(), selected.join("nested")]));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ignores_default_patterns() {
        assert!(is_ignored(".git"));
        assert!(is_ignored("module.pyc"));
        assert!(is_ignored("notes~"));
        assert!(!is_ignored(".gitignore"));
    }
}
