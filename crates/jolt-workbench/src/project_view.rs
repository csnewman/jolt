//! The Project tool window: a tree of the project's files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui::{
    App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window, actions, div, px, uniform_list,
};
use jolt_ui::current_theme::{tree, window};
use jolt_ui::icons::{file_types, general, nodes};
use jolt_ui::{ActiveTheme, icon};

actions!(project_view, [SelectNext, SelectPrevious, ExpandSelected, CollapseSelected, OpenSelected]);

const KEY_CONTEXT: &str = "ProjectView";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, Some(KEY_CONTEXT)),
        KeyBinding::new("up", SelectPrevious, Some(KEY_CONTEXT)),
        KeyBinding::new("right", ExpandSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("left", CollapseSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("enter", OpenSelected, Some(KEY_CONTEXT)),
    ]);
}

/// Emitted when the user opens a file from the tree.
pub struct OpenFile(pub PathBuf);

struct Row {
    path: PathBuf,
    name: SharedString,
    depth: usize,
    is_dir: bool,
}

pub struct ProjectView {
    root: PathBuf,
    root_location: SharedString,
    rows: Vec<Row>,
    expanded: HashSet<PathBuf>,
    selected: Option<usize>,
    focus_handle: FocusHandle,
    scroll_handle: UniformListScrollHandle,
}

impl EventEmitter<OpenFile> for ProjectView {}

impl Focusable for ProjectView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ProjectView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            root_location: display_location(&root).into(),
            expanded: HashSet::from([root.clone()]),
            root,
            rows: Vec::new(),
            selected: Some(0),
            focus_handle: cx.focus_handle(),
            scroll_handle: UniformListScrollHandle::new(),
        };
        view.rebuild_rows();
        view
    }

    fn rebuild_rows(&mut self) {
        let selected_path = self.selected.and_then(|index| self.rows.get(index)).map(|row| row.path.clone());
        let root_name = self
            .root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.root.display().to_string());
        let mut rows = vec![Row { path: self.root.clone(), name: root_name.into(), depth: 0, is_dir: true }];
        if self.expanded.contains(&self.root) {
            self.push_children(&self.root.clone(), 1, &mut rows);
        }
        self.rows = rows;
        if let Some(path) = selected_path {
            self.selected = self.rows.iter().position(|row| row.path == path).or(Some(0));
        }
    }

    fn push_children(&self, dir: &Path, depth: usize, rows: &mut Vec<Row>) {
        for (path, is_dir) in list_dir(dir) {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let expanded = is_dir && self.expanded.contains(&path);
            rows.push(Row { path: path.clone(), name: name.into(), depth, is_dir });
            if expanded {
                self.push_children(&path, depth + 1, rows);
            }
        }
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index) else { return };
        if !row.is_dir {
            return;
        }
        if !self.expanded.remove(&row.path) {
            self.expanded.insert(row.path.clone());
        }
        self.rebuild_rows();
        cx.notify();
    }

    fn click_row(&mut self, index: usize, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(index);
        window.focus(&self.focus_handle, cx);
        if event.click_count() >= 2 {
            self.open(index, cx);
        }
        cx.notify();
    }

    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index) else { return };
        if row.is_dir {
            self.toggle(index, cx);
        } else {
            cx.emit(OpenFile(row.path.clone()));
        }
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        let index = index.min(self.rows.len().saturating_sub(1));
        self.selected = Some(index);
        self.scroll_handle.scroll_to_item(index, gpui::ScrollStrategy::Nearest);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.selected.map_or(0, |index| index + 1);
        self.select(next, cx);
    }

    fn select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        let previous = self.selected.map_or(0, |index| index.saturating_sub(1));
        self.select(previous, cx);
    }

    fn expand_selected(&mut self, _: &ExpandSelected, _: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected else { return };
        let Some(row) = self.rows.get(index) else { return };
        if row.is_dir && !self.expanded.contains(&row.path) {
            self.toggle(index, cx);
        } else if row.is_dir {
            self.select(index + 1, cx);
        }
    }

    /// Collapses the selected folder, or selects the parent of a collapsed node, like `JTree`.
    fn collapse_selected(&mut self, _: &CollapseSelected, _: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected else { return };
        let Some(row) = self.rows.get(index) else { return };
        if row.is_dir && self.expanded.contains(&row.path) {
            self.toggle(index, cx);
        } else if let Some(parent) = self.rows[..index].iter().rposition(|r| r.depth + 1 == row.depth) {
            self.select(parent, cx);
        }
    }

    fn open_selected(&mut self, _: &OpenSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.selected {
            self.open(index, cx);
        }
    }

    fn render_row(&self, index: usize, focused: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let row = &self.rows[index];
        let selected = self.selected == Some(index);
        let indent = tree::child_indent(theme) * row.depth as f32;
        let expanded = row.is_dir && self.expanded.contains(&row.path);

        let chevron = if row.is_dir {
            let path = if expanded { general::CHEVRON_DOWN } else { general::CHEVRON_RIGHT };
            div()
                .id(("chevron", index))
                .flex_none()
                .size(px(16.))
                .child(icon(path))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle(index, cx);
                }))
                .into_any_element()
        } else {
            div().flex_none().size(px(16.)).into_any_element()
        };

        let (node_icon, is_root) = if index == 0 {
            (nodes::MODULE, true)
        } else if row.is_dir {
            (nodes::FOLDER, false)
        } else {
            (file_icon(&row.name), false)
        };

        let mut label = div()
            .flex()
            .flex_none()
            .gap(px(4.))
            .child(div().child(row.name.clone()).when(is_root, |d| d.font_weight(FontWeight::SEMIBOLD)));
        if is_root {
            label = label.child(div().text_color(window::info_foreground(theme)).child(self.root_location.clone()));
        }

        let selection = tree::selection_background(theme, focused);
        div()
            .id(("row", index))
            .h(tree::row_height(theme))
            .w_full()
            .px(px(12.))
            .flex()
            .items_center()
            .child(
                div()
                    .h_full()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .pl(indent + px(1.))
                    .rounded(px(4.))
                    .when(selected, |d| d.bg(selection))
                    .child(chevron)
                    // The node icon sits 5px after the expand arrow and 3px before the text.
                    .child(div().ml(px(1.)).mr(px(-1.)).child(icon(node_icon)))
                    .child(label),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.click_row(index, event, window, cx)
            }))
    }
}

impl Render for ProjectView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.contains_focused(window, cx);
        let foreground = tree::foreground(cx.theme());
        div()
            .id("project-view")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::expand_selected))
            .on_action(cx.listener(Self::collapse_selected))
            .on_action(cx.listener(Self::open_selected))
            .size_full()
            .text_color(foreground)
            .child(
                uniform_list(
                    "project-rows",
                    self.rows.len(),
                    cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                        range.map(|index| this.render_row(index, focused, cx)).collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll_handle)
                // `Tree.border`.
                .pt(px(4.))
                .size_full(),
            )
    }
}

use gpui::prelude::FluentBuilder as _;

/// File names IntelliJ hides by default (`FileTypeManagerImpl.DEFAULT_IGNORED`).
const IGNORED: &[&str] = &[
    "*.pyc", "*.pyo", "*.rbc", "*.yarb", "*~", ".DS_Store", ".git", ".hg", ".mypy_cache", ".pytest_cache",
    ".ruff_cache", ".svn", "CVS", "__pycache__", "_svn", "vssver.scc", "vssver2.scc",
];

fn is_ignored(name: &str) -> bool {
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
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false)
                || entry.path().is_dir();
            (entry.path(), is_dir)
        })
        .collect();
    entries.sort_by_key(|(path, is_dir)| {
        (!is_dir, path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default())
    });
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
