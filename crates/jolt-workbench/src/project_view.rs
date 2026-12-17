// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-api/src/com/intellij/ide/util/treeView/NodeRenderer.java (the node's text and location)
// - platform/editor-ui-api/src/com/intellij/ide/projectView/PresentationData.kt (the location prefix)
// - platform/platform-impl/src/com/intellij/openapi/fileTypes/impl/FileTypeManagerImpl.java (ignored names)

//! The Project tool window: a tree of the project's files.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window};
use jolt_ui::ActiveTheme;
use jolt_ui::colored_text::{ColoredCell, Fragment};
use jolt_ui::current_theme::{tree as tree_theme, window};
use jolt_ui::icons::{file_types, nodes};
use jolt_ui::tree::{Tree, TreeEvent, TreeLayout, TreeNode};

/// Emitted when the user opens a file from the tree.
pub struct OpenFile(pub PathBuf);

/// Emitted for a right click: the node it selected, if any, and where (`PopupHandler`).
pub struct ShowContextMenu {
    pub path: Option<PathBuf>,
    pub position: gpui::Point<gpui::Pixels>,
}

pub struct ProjectView {
    root: PathBuf,
    tree: Entity<Tree<PathBuf>>,
}

impl EventEmitter<OpenFile> for ProjectView {}
impl EventEmitter<ShowContextMenu> for ProjectView {}

impl Focusable for ProjectView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.tree.focus_handle(cx)
    }
}

impl ProjectView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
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
            let root = root.clone();
            tree.set_cell_width(move |row, window, cx| project_cell(row, &root, &location, 0., cx).preferred_width(window, cx));
            tree
        });
        cx.subscribe(&tree, |this, _, event: &TreeEvent<PathBuf>, cx| match event {
            // Folders load their children when they expand.
            TreeEvent::ExpansionChanged(_) => this.rebuild(cx),
            TreeEvent::Activated(path) => cx.emit(OpenFile(path.clone())),
            TreeEvent::ContextMenu { id, position } => cx.emit(ShowContextMenu { path: id.clone(), position: *position }),
            TreeEvent::SelectionChanged(_) | TreeEvent::Opened(_) => {}
        })
        .detach();
        // Files take their status's color as version control refreshes (`FileStatusListener`).
        cx.observe_global::<crate::commit_view::FileStatuses>(|this, cx| this.tree.update(cx, |_, cx| cx.notify())).detach();
        let view = Self { root: root.clone(), tree };
        view.tree.update(cx, |tree, cx| {
            tree.expand_all_of([root.clone()], cx);
            tree.select(Some(root.clone()), cx);
        });
        let mut view = view;
        view.rebuild(cx);
        view
    }

    /// Whether the tree is scrolled away from its top, which draws the header's bottom line.
    pub fn is_scrolled(&self, cx: &App) -> bool {
        self.tree.read(cx).is_scrolled()
    }

    /// Where a popup for the selection shows, in window coordinates.
    pub fn popup_location(&self, cx: &App) -> Option<gpui::Point<gpui::Pixels>> {
        self.tree.read(cx).popup_location()
    }

    /// Reads the folders again and selects `path`, its folders expanded (`ProjectView.selectPsiElement`).
    pub fn select(&mut self, path: &Path, cx: &mut Context<Self>) {
        let folders: Vec<PathBuf> =
            path.ancestors().skip(1).take_while(|folder| folder.starts_with(&self.root)).map(Path::to_path_buf).collect();
        self.tree.update(cx, |tree, cx| tree.expand_all_of(folders, cx));
        self.rebuild(cx);
        self.tree.update(cx, |tree, cx| tree.select(Some(path.to_path_buf()), cx));
    }

    /// Reads the folders again (`ProjectView.refresh`).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }

    /// The tree's structure: the project's folder, and the children of the expanded folders.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        fn node(path: &Path, is_dir: bool, expanded: &std::collections::HashSet<PathBuf>) -> TreeNode<PathBuf> {
            if !is_dir {
                return TreeNode::leaf(path.to_path_buf());
            }
            let children = if expanded.contains(path) {
                list_dir(path).into_iter().map(|(child, is_dir)| node(&child, is_dir, expanded)).collect()
            } else {
                Vec::new()
            };
            TreeNode::branch(path.to_path_buf(), children)
        }
        let root = self.root.clone();
        self.tree.update(cx, |tree, cx| {
            let roots = vec![node(&root, true, tree.expanded())];
            tree.set_roots(roots, cx);
        });
    }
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

/// The entries of `dir`, folders first, then files, each sorted case-insensitively.
fn list_dir(dir: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<(PathBuf, bool)> = entries
        .filter_map(Result::ok)
        .filter(|entry| !is_ignored(&entry.file_name().to_string_lossy()))
        .map(|entry| {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false) || entry.path().is_dir();
            (entry.path(), is_dir)
        })
        .collect();
    entries.sort_by_key(|(path, is_dir)| (!is_dir, path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()));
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
    fn ignores_default_patterns() {
        assert!(is_ignored(".git"));
        assert!(is_ignored("module.pyc"));
        assert!(is_ignored("notes~"));
        assert!(!is_ignored(".gitignore"));
    }
}
