// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/ui.tree/src/com/intellij/ui/tree/ui/ClassicPainter.java
// - platform/ui.tree/src/com/intellij/ui/tree/ui/DefaultTreeUI.java (row and selection bounds)
// - platform/platform-api/src/com/intellij/ui/SimpleColoredComponent.java (renderer insets)

//! The Project tool window: a tree of the project's files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window, actions, canvas, div, px, uniform_list,
};
use jolt_ui::FontMetrics;
use jolt_ui::scrollbar::{self, Axis, ScrollRange, Scrollbar};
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
    scrollbar: Entity<Scrollbar>,
}

impl EventEmitter<OpenFile> for ProjectView {}

impl Focusable for ProjectView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ProjectView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let scroll_handle = UniformListScrollHandle::new();
        let scrollbar = {
            let handle = scroll_handle.clone();
            let this = cx.weak_entity();
            cx.new(move |_| {
                Scrollbar::new(Axis::Vertical, false, move |offset, _, cx| {
                    let base = handle.0.borrow().base_handle.clone();
                    let current = base.offset();
                    base.set_offset(gpui::point(current.x, -offset));
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
            })
        };
        let mut view = Self {
            root_location: display_location(&root).into(),
            expanded: HashSet::from([root.clone()]),
            root,
            rows: Vec::new(),
            selected: Some(0),
            focus_handle: cx.focus_handle(),
            scroll_handle,
            scrollbar,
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
            div().into_any_element()
        };

        let (node_icon, is_root) = if index == 0 {
            (nodes::MODULE, true)
        } else if row.is_dir {
            (nodes::FOLDER, false)
        } else {
            (file_icon_for(&row.path), false)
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
        let geometry = RowGeometry::new(row.depth + 1, row.is_dir, cx);
        div()
            .id(("row", index))
            .relative()
            .h(geometry.height)
            .w_full()
            // `DefaultTreeUI.paint`: the selection spans the tree less `HORIZONTAL_SELECTION_OFFSET`
            // (12) on each side, with `Tree.Selection.arc` corners.
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(HORIZONTAL_SELECTION_OFFSET))
                        .right(px(HORIZONTAL_SELECTION_OFFSET))
                        .rounded(tree::selection_radius(theme))
                        .bg(selection),
                )
            })
            .children(geometry.control_x.map(|x| div().absolute().left(x).top(geometry.icon_y).child(chevron)))
            .child(div().absolute().left(geometry.icon_x).top(geometry.icon_y).child(icon(node_icon)))
            .child(
                div()
                    .absolute()
                    .left(geometry.text_x)
                    .top(geometry.text_top)
                    .line_height(geometry.text_line_height)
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
        // The tree's scroll pane: the range the list laid out, for the overlay scroll bar.
        let range = self.scrollbar.read(cx).range();
        let handle = self.scroll_handle.clone();
        let scrollbar = self.scrollbar.clone();
        div()
            .id("project-view")
            .relative()
            .on_mouse_move(move |_, _, cx| scrollbar.update(cx, |bar, cx| bar.pane_mouse_moved(cx)))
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
                .pt(tree::insets(cx.theme()).top)
                .pb(tree::insets(cx.theme()).bottom)
                // An opaque scroll bar takes its width from the viewport.
                .pr(if self.scrollbar.read(cx).takes_space(cx) { scrollbar::THICKNESS } else { px(0.) })
                .size_full(),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, _, _| {
                        let base = handle.0.borrow().base_handle.clone();
                        let viewport = bounds.size.height;
                        range.set(ScrollRange {
                            content: viewport + base.max_offset().y,
                            viewport,
                            offset: -base.offset().y,
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(scrollbar::overlay(&self.scrollbar, Axis::Vertical, false))
    }
}

use gpui::prelude::FluentBuilder as _;

/// `DefaultTreeUI.HORIZONTAL_SELECTION_OFFSET`.
const HORIZONTAL_SELECTION_OFFSET: f32 = 12.;
/// `ClassicPainter.GAP`: the least space between the expand control and the renderer.
const CLASSIC_PAINTER_GAP: i32 = 2;
/// The expand control's width: the New UI chevron icons are 16px.
const CONTROL_WIDTH: i32 = 16;

/// Where a row's parts go, from the tree's left edge (`ClassicPainter` offsets after the tree's
/// insets, then the renderer's `SimpleColoredComponent` defaults: ipad 1,2, icon-text gap 2, an
/// empty 1px border before the text).
struct RowGeometry {
    height: gpui::Pixels,
    control_x: Option<gpui::Pixels>,
    icon_x: gpui::Pixels,
    icon_y: gpui::Pixels,
    text_x: gpui::Pixels,
    text_top: gpui::Pixels,
    text_line_height: gpui::Pixels,
}

impl RowGeometry {
    /// `depth` counts the hidden root, as `TreeUtil.getNodeDepth` does: the project node is 1.
    fn new(depth: usize, expandable: bool, cx: &App) -> Self {
        const IPAD_LEFT: i32 = 2;
        const ICON_TEXT_GAP: i32 = 2;
        const BORDER_LEFT: i32 = 1;
        const ICON: i32 = 16;
        let theme = cx.theme();
        let insets_left = f32::from(tree::insets(theme).left) as i32;
        let left = (CONTROL_WIDTH / 2).max(tree::left_child_indent(theme));
        let right = tree::right_child_indent(theme).max(0);
        let depth = depth as i32;
        let levels = (depth - 1) * (left + right);
        // `getControlOffset` and `getRendererOffset`.
        let control = expandable.then(|| levels + left - CONTROL_WIDTH / 2);
        let renderer = levels + (CONTROL_WIDTH + left - CONTROL_WIDTH / 2 + CLASSIC_PAINTER_GAP).max(left + right);
        let renderer_x = insets_left + renderer;

        let height = f32::from(tree::row_height(theme)) as i32;
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.colored_component_baseline(height);
        Self {
            height: px(height as f32),
            control_x: control.map(|x| px((insets_left + x) as f32)),
            icon_x: px((renderer_x + IPAD_LEFT) as f32),
            // Both the control and the icon are centered vertically in the row.
            icon_y: px(((height - ICON) / 2) as f32),
            text_x: px((renderer_x + IPAD_LEFT + ICON + ICON_TEXT_GAP + BORDER_LEFT) as f32),
            text_top: metrics.top_for_baseline(baseline),
            text_line_height: metrics.line_height(),
        }
    }
}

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
    if read > 0 && !head[..read].contains(&0) && utf8 {
        file_types::TEXT
    } else {
        icon
    }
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
