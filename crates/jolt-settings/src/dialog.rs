// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/options/newEditor/SettingsEditor.java
// - platform/platform-impl/src/com/intellij/openapi/options/newEditor/SettingsTreeView.java
// - platform/platform-impl/src/com/intellij/openapi/options/newEditor/ConfigurableEditorBanner.java
// - platform/platform-impl/src/com/intellij/openapi/options/newEditor/SettingsDialog.java

//! The Settings dialog: the page tree with its search field at the left, the selected page with
//! its breadcrumb banner at the right, and the dialog buttons below.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyBinding,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled,
    ScrollHandle, Subscription, Window, actions, canvas, div, point, prelude::FluentBuilder as _, px,
};
use jolt_ui::button::{Button, HelpButton};
use jolt_ui::scrollbar::{self, Scrollbar};
use jolt_ui::text_field::{TextField, TextFieldEvent, TextFieldStyle};
use jolt_ui::text_metrics::java_string_width;
use jolt_ui::{ActiveTheme, FontMetrics, PerformAction, icon};

use crate::pages::Page;
use crate::registry::{self, SettingsNode};
use crate::spotlight::Spotlight;

pub const TITLE: &str = "Settings";
/// `SettingsNonModalDialog`'s initial size: the whole window, the title bar included.
pub const WIDTH: Pixels = px(900.);
pub const HEIGHT: Pixels = px(700.);
/// The macOS title bar the content starts below (the root pane's top inset).
pub const TITLE_BAR_HEIGHT: Pixels = px(29.);

/// `SettingsTreeView`: rows sized by their renderer, a 21 pixel label inside an `empty(2, 10)`
/// border; each level 16 pixels in from a 3 pixel margin; the node icon (the chevron, or an
/// empty 16 pixel icon) then a 4 pixel gap and the text, whose label has its own 1 pixel border.
const ROW_HEIGHT: f32 = 25.;
const LABEL_HEIGHT: i32 = 21;
const MARGIN: f32 = 3.;
const INDENT: f32 = 16.;
const RENDERER_INSET: f32 = 10.;
const ICON_GAP: f32 = 4.;
/// `SettingsTreeView` caps the width a row asks of the left panel.
const MAX_ROW_WIDTH: f32 = 300.;
/// The splitter's default proportion (`settings.editor.splitter.proportion`).
const PROPORTION: f32 = 0.2;
/// The search strip above the tree: `empty(7, 5, 6, 5)` around a 34 pixel search field.
const SEARCH_STRIP: f32 = 47.;
/// The banner (`empty(5, 6, 6, 10)` around 23 pixel breadcrumbs) and its toolbar of three 26x24
/// buttons inside (5, 7) insets.
const BANNER_HEIGHT: f32 = 34.;
const TOOLBAR_WIDTH: f32 = 92.;
/// The button panel: a one pixel line, then `empty(8, 12)` around 34 pixel buttons.
const BUTTON_PANEL: f32 = 51.;
/// A page's border (`ConfigurableCardPanel`): (11, 16, 16, 16).
const PAGE_TOP: f32 = 11.;
const PAGE_SIDE: f32 = 16.;
/// `ConfigurablesListPanel`: the links under a group's description, indented as a check box's
/// text (`SpacingConfiguration.horizontalIndent`), 4 pixels apart, 11 below the description.
const LINK_INDENT: f32 = 24.;
const LINK_GAP: f32 = 4.;
const DESCRIPTION_GAP: f32 = 11.;
/// The page shown first (`SettingsEditor`): Appearance.
const FIRST_PAGE: &str = "preferences.lookFeel";

actions!(settings, [Cancel, Confirm, SelectUp, SelectDown, Collapse, Expand, ToggleRow]);

/// The dialog's key bindings: Escape and Enter on the window, the arrows in the tree.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, Some("SettingsDialog")),
        KeyBinding::new("enter", Confirm, Some("SettingsDialog")),
        KeyBinding::new("up", SelectUp, Some("SettingsTree")),
        KeyBinding::new("down", SelectDown, Some("SettingsTree")),
        KeyBinding::new("left", Collapse, Some("SettingsTree")),
        KeyBinding::new("right", Expand, Some("SettingsTree")),
        KeyBinding::new("enter", ToggleRow, Some("SettingsTree")),
    ]);
}

/// The page the dialog showed last, which it opens on next time.
struct LastPage(&'static str);

impl gpui::Global for LastPage {}

/// A visible row of the tree.
pub(crate) struct Row {
    pub id: &'static str,
    pub name: SharedString,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub project_level: bool,
}

pub struct SettingsDialog {
    tree: Vec<SettingsNode>,
    expanded: HashSet<&'static str>,
    selected: &'static str,
    /// Pages visited, for the banner's back and forward buttons (`History`).
    history: Vec<&'static str>,
    history_index: usize,
    search: Entity<TextField>,
    focus_handle: FocusHandle,
    tree_focus: FocusHandle,
    /// The left panel's minimum width, which grows as rows wider than it are painted
    /// (`SettingsTreeView` raises the tree's minimum for each row it renders).
    tree_min_width: f32,
    /// The pages shown so far (`ConfigurableEditor` builds them lazily and keeps them).
    pages: HashMap<&'static str, Page>,
    /// The settings search's index, and the pages the filter finds by their options
    /// (`ConfigurableHit.contentHits`), with the filter they are for.
    search_index: crate::search::SearchIndex,
    /// Whether the spotlight may still scroll the page to its first option, until it has once
    /// (`SpotlightPainter.DO_NOT_SCROLL`, cleared when another page shows).
    spotlight_scrolls: Rc<std::cell::Cell<bool>>,
    /// The filter the spotlight follows: the search's, 200 milliseconds after it last changed
    /// (`SpotlightPainter.updateLater`), with a count of the changes to tell the last one.
    spotlight_filter: String,
    filter_changes: usize,
    content_hits: (String, HashSet<&'static str>),
    /// The tree's and the page's scroll panes and their bars.
    tree_scroll: ScrollHandle,
    tree_scrollbar: Entity<Scrollbar>,
    page_scroll: ScrollHandle,
    page_scrollbar: Entity<Scrollbar>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for SettingsDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl SettingsDialog {
    pub(crate) fn focus_tree(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.tree_focus, cx);
    }

    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tree = registry::build_tree(&registry::bundles());
        let search = cx.new(TextField::new);
        let subscriptions = vec![cx.subscribe(&search, |this, _, _: &TextFieldEvent, cx| this.filter_changed(cx))];
        let tree_focus = cx.focus_handle();
        let (tree_scroll, page_scroll) = (ScrollHandle::new(), ScrollHandle::new());
        let tree_scrollbar = scrollbar::for_handle(&tree_scroll, cx);
        let page_scrollbar = scrollbar::for_handle(&page_scroll, cx);
        let search_index = crate::pages::search_index(cx);
        let mut dialog = Self {
            search_index,
            spotlight_scrolls: Rc::new(std::cell::Cell::new(true)),
            spotlight_filter: String::new(),
            filter_changes: 0,
            content_hits: (String::new(), HashSet::new()),
            tree_scroll,
            tree_scrollbar,
            page_scroll,
            page_scrollbar,
            tree,
            expanded: HashSet::new(),
            selected: "",
            history: Vec::new(),
            history_index: 0,
            search,
            focus_handle: cx.focus_handle(),
            tree_focus,
            tree_min_width: 0.,
            pages: HashMap::new(),
            _subscriptions: subscriptions,
        };
        // The page shown last (`settings.editor.selected.configurable`), else Appearance.
        let last = cx.try_global::<LastPage>().map(|page| page.0).filter(|id| dialog.node(id).is_some());
        let first = last.unwrap_or(if dialog.node(FIRST_PAGE).is_some() { FIRST_PAGE } else { dialog.tree.first().map_or("", |n| n.id) });
        dialog.select(first, cx);
        dialog
    }

    fn filter(&self, cx: &App) -> String {
        self.search.read(cx).text().trim().to_lowercase()
    }

    pub(crate) fn rows(&self, cx: &App) -> Vec<Row> {
        let filter = self.filter(cx);
        let path = find_by_path(&self.tree, &filter);
        let hits = Hits { filter: &filter, content: &self.content_hits.1, path };
        let mut rows = Vec::new();
        for node in &self.tree {
            self.push_rows(node, 1, &hits, false, false, &mut rows);
        }
        rows
    }

    /// `SettingsFilter`: with a filter, the nodes whose names contain it (`nameHits`) and
    /// everything under them, the nodes whose options match it (`contentHits`), and their
    /// ancestors, all expanded; otherwise the expanded nodes' children.
    fn push_rows(&self, node: &SettingsNode, depth: usize, hits: &Hits, under_hit: bool, project: bool, rows: &mut Vec<Row>) {
        let filtering = !hits.filter.is_empty();
        let name_hit = under_hit || hits.name_hit(node);
        if filtering && !name_hit && !hits.content.contains(node.id) && !hits.below(node) {
            return;
        }
        let project_level = project || node.project_level;
        let expanded = if filtering { true } else { self.expanded.contains(node.id) };
        rows.push(Row {
            id: node.id,
            name: node.name.clone().into(),
            depth,
            has_children: !node.children.is_empty(),
            expanded,
            project_level,
        });
        if expanded {
            for child in &node.children {
                self.push_rows(child, depth + 1, hits, filtering && name_hit, project_level, rows);
            }
        }
    }

    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        let filter = self.filter(cx);
        self.filter_changes += 1;
        let change = self.filter_changes;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
            this.update(cx, |this, cx| {
                if this.filter_changes == change {
                    this.spotlight_filter = this.filter(cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        let inserted = filter.len() > self.content_hits.0.len();
        let path = find_by_path(&self.tree, &filter);
        let content = match path {
            Some(id) => HashSet::from([id]),
            None if filter.is_empty() => HashSet::new(),
            None => self.search_index.pages(&filter).unwrap_or_default(),
        };
        self.content_hits = (filter.clone(), content);
        let rows = self.rows(cx);
        let hits = Hits { filter: &filter, content: &self.content_hits.1, path };
        // `SettingsFilter.update`: the selection moves when its page is no hit, as text is typed
        // or when the page is filtered out: to the first page found by name, else by its options.
        let selected = self.node(self.selected);
        let is_hit = selected.is_some_and(|node| hits.name_hit(node) || hits.content.contains(node.id));
        let shown = rows.iter().any(|row| row.id == self.selected);
        if !filter.is_empty() && !is_hit && (inserted || !shown) {
            let by_name = rows.iter().find(|row| self.node(row.id).is_some_and(|node| hits.name_hit(node)));
            let by_content = || {
                rows.iter().find(|row| hits.content.contains(row.id) && self.node(row.id).is_some_and(|node| !node.is_group))
            };
            if let Some(row) = by_name.or_else(by_content) {
                let id = row.id;
                self.select(id, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn node(&self, id: &str) -> Option<&SettingsNode> {
        self.tree.iter().find_map(|node| node.find(id))
    }

    /// The nodes from the top level down to `id`, for the banner's breadcrumbs.
    pub(crate) fn path(&self, id: &str) -> Vec<&SettingsNode> {
        fn walk<'a>(node: &'a SettingsNode, id: &str, path: &mut Vec<&'a SettingsNode>) -> bool {
            path.push(node);
            if node.id == id || node.children.iter().any(|child| walk(child, id, path)) {
                return true;
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        for node in &self.tree {
            if walk(node, id, &mut path) {
                break;
            }
        }
        path
    }

    pub(crate) fn select(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.selected == id {
            return;
        }
        // Each page has its own scroll pane, which starts at the top.
        self.page_scroll.set_offset(point(px(0.), px(0.)));
        self.spotlight_scrolls.set(true);
        // The ancestors open so the selected row shows.
        let ancestors: Vec<&'static str> = self.path(id).iter().map(|node| node.id).collect();
        for ancestor in &ancestors[..ancestors.len().saturating_sub(1)] {
            self.expanded.insert(ancestor);
        }
        self.selected = id;
        cx.set_global(LastPage(id));
        self.ensure_page(id, cx);
        self.history.truncate(self.history_index + 1);
        self.history.push(id);
        self.history_index = self.history.len() - 1;
        cx.notify();
    }

    /// Builds the page for `id` the first time it is shown; its changes update the dialog (the
    /// Apply button).
    fn ensure_page(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.pages.contains_key(id) {
            return;
        }
        if let Some(page) = Page::create(id, cx) {
            page.observe(cx);
            self.pages.insert(id, page);
        }
    }

    fn is_modified(&self, cx: &App) -> bool {
        self.pages.values().any(|page| page.is_modified(cx))
    }

    /// Applies every modified page (`SettingsEditor.apply`).
    fn apply(&mut self, cx: &mut Context<Self>) {
        for page in self.pages.values() {
            if page.is_modified(cx) {
                page.apply(cx);
            }
        }
        crate::storage::save(cx);
        cx.notify();
    }

    pub(crate) fn toggle(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id);
        }
        cx.notify();
    }

    fn can_go(&self, back: bool) -> bool {
        if back { self.history_index > 0 } else { self.history_index + 1 < self.history.len() }
    }

    pub(crate) fn go(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.can_go(back) {
            self.history_index = if back { self.history_index - 1 } else { self.history_index + 1 };
            self.selected = self.history[self.history_index];
            self.ensure_page(self.selected, cx);
            cx.notify();
        }
    }

    /// `SettingsEditor.cancel`: Escape first clears the filter; then the window closes.
    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.read(cx).text().is_empty() {
            self.search.update(cx, |field, cx| field.set_text("", cx));
            return;
        }
        window.remove_window();
    }

    /// OK: applies the changes and closes.
    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.apply(cx);
        window.remove_window();
    }

    /// `ACTION_FIND` (⌘F): focuses the search field with its text selected.
    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |field, cx| field.select_all(cx));
        TextField::focus(&self.search, window, cx);
    }

    fn move_selection(&mut self, down: bool, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let Some(index) = rows.iter().position(|row| row.id == self.selected) else { return };
        let next = if down { (index + 1).min(rows.len() - 1) } else { index.saturating_sub(1) };
        let id = rows[next].id;
        self.select(id, cx);
    }

    /// The text field's actions the dialog takes: Escape, and Up and Down to move in the tree.
    fn perform(&mut self, action: &PerformAction, window: &mut Window, cx: &mut Context<Self>) {
        match action.id.as_ref() {
            "Find" => self.find(window, cx),
            "EditorEscape" => self.cancel(&Cancel, window, cx),
            "EditorEnter" => window.focus(&self.tree_focus, cx),
            "EditorUp" => self.move_selection(false, cx),
            "EditorDown" => self.move_selection(true, cx),
            _ => cx.propagate(),
        }
    }
}

/// The page a settings path names (`findGroupsByPath`): its parts, split at " | " and without a
/// leading "Jolt", "Settings", "Preferences" or "File | Settings", name nodes from the top level
/// down, ignoring case; the last node matched is the hit.
fn find_by_path(tree: &[SettingsNode], filter: &str) -> Option<&'static str> {
    path_hit(tree, filter).map(|(id, _)| id)
}

/// The page a settings path names, and the rest of the path after it, which the spotlight looks
/// for (`ConfigurableHit.spotlightFilter`).
fn path_hit(tree: &[SettingsNode], filter: &str) -> Option<(&'static str, String)> {
    const SEPARATOR: &str = " | ";
    if !filter.contains(SEPARATOR) {
        return None;
    }
    let mut parts: Vec<&str> = filter.split(SEPARATOR).map(str::trim).collect();
    for prefix in ["Jolt", "File | Settings", "Preferences", "Settings"] {
        let prefix: Vec<&str> = prefix.split(SEPARATOR).map(str::trim).collect();
        if parts.len() >= prefix.len() && parts.iter().zip(&prefix).all(|(part, word)| part.eq_ignore_ascii_case(word)) {
            parts.drain(..prefix.len());
        }
    }
    let mut current = tree;
    let mut matched = None;
    let mut used = 0;
    for part in &parts {
        let Some(node) = current.iter().find(|node| node.name.eq_ignore_ascii_case(part)) else { break };
        matched = Some(node.id);
        used += 1;
        if node.children.is_empty() {
            break;
        }
        current = &node.children;
    }
    matched.map(|id| (id, parts[used..].join(" ")))
}

/// What a filter finds: the pages whose names contain it, and the pages its words find in their
/// options.
struct Hits<'a> {
    filter: &'a str,
    content: &'a HashSet<&'static str>,
    /// The page a settings path such as "Editor | Font" names, which is then the only hit.
    path: Option<&'static str>,
}

impl Hits<'_> {
    fn name_hit(&self, node: &SettingsNode) -> bool {
        match self.path {
            Some(id) => node.id == id,
            None => node.name.to_lowercase().contains(self.filter),
        }
    }

    /// Whether a node below this one is a hit, so this one shows as its ancestor.
    fn below(&self, node: &SettingsNode) -> bool {
        node.children.iter().any(|child| self.name_hit(child) || self.content.contains(child.id) || self.below(child))
    }
}

/// Text placed by its baseline, in the UI font.
fn text_at(x: f32, baseline: i32, text: impl Into<SharedString>, weight: FontWeight, color: gpui::Hsla, metrics: &FontMetrics, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    div()
        .absolute()
        .left(px(x))
        .top(metrics.top_for_baseline(baseline))
        .h(metrics.line_height())
        .line_height(metrics.line_height())
        .font(jolt_ui::fonts::ui_font(&theme.ui_font_family))
        .font_weight(weight)
        .text_size(theme.ui_font_size)
        .text_color(color)
        .whitespace_nowrap()
        .child(text.into())
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let background = theme.color_or("Panel.background", 0x191A1C);
        let border = theme.color_or("Borders.color", 0x26282C);
        let family = theme.ui_font_family.clone();
        let font = jolt_ui::fonts::ui_font(&family);
        let ui_size = theme.ui_font_size;
        let width = f32::from(window.viewport_size().width);

        // The spotlight lights the page's options that answer the filter while the tree or the
        // search field has the focus (`SettingsEditor.installSpotlightRemover`).
        let filter = &self.spotlight_filter;
        let searching = self.tree_focus.is_focused(window) || self.search.read(cx).is_focused(window);
        let spotlight_filter = if searching && !filter.is_empty() {
            path_hit(&self.tree, filter).map_or(filter.clone(), |(_, rest)| rest)
        } else {
            String::new()
        };
        let spotlight = Spotlight { filter: spotlight_filter, holes: Default::default() };
        cx.set_global(spotlight.clone());

        // The left panel: the splitter's proportion, or the tree's minimum when that is wider
        // (`HONOR_THE_FIRST_MIN_SIZE`).
        let rows = self.rows(cx);
        let bold = jolt_ui::fonts::ui_font(&family);
        for row in &rows {
            let weight = if row.depth == 1 { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
            let font = gpui::Font { weight, ..bold.clone() };
            let text = f32::from(java_string_width(&row.name, &font, ui_size, window));
            let bar_shown = {
                let range = self.tree_scrollbar.read(cx).range().get();
                range.content > range.viewport
            };
            let project = if row.project_level { ICON_GAP + 9. } else { 0. };
            let row_width = MARGIN + INDENT * (row.depth - 1) as f32 + RENDERER_INSET + 16. + ICON_GAP + 1. + text + 1. + project + RENDERER_INSET;
            // A shown scroll bar's width counts too.
            let bar = if bar_shown { f32::from(scrollbar::THICKNESS) } else { 0. };
            self.tree_min_width = self.tree_min_width.max((row_width + bar).min(MAX_ROW_WIDTH).ceil());
        }
        let left_width = (PROPORTION * (width - 1.)).round().max(self.tree_min_width);

        div()
            .id("settings")
            .key_context("SettingsDialog")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::perform))
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .font(font)
            .text_size(ui_size)
            .child(self.render_title_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_left(rows, left_width, window, cx))
                    .child(div().w(px(1.)).h_full().flex_none().bg(border))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(self.render_banner(window, cx))
                            .child({
                                // An opaque bar takes its room from the page while it shows.
                                let bar_room = if self.page_scrollbar.read(cx).takes_space(cx) { scrollbar::THICKNESS } else { px(0.) };
                                let page = div()
                                    .id("settings-page")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.page_scroll)
                                    .child(self.render_page(width - left_width - 1. - f32::from(bar_room), cx));
                                scrollbar::vertical_pane(page, &self.page_scroll, &self.page_scrollbar, cx)
                                    .flex_1()
                                    .min_h_0()
                                    .child(self.render_spotlight(spotlight.holes.clone(), background, cx))
                            }),
                    ),
            )
            .child(div().h(px(1.)).w_full().flex_none().bg(border))
            .child(self.render_buttons(cx))
    }
}

impl SettingsDialog {
    /// The title macOS draws in IntelliJ's full-window-content title bar ("Settings – project");
    /// gpui hides the native title of a transparent title bar, so it is drawn here.
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = cx.try_global::<crate::DialogTitle>().map_or(SharedString::from(TITLE), |title| title.0.clone());
        div()
            .h(TITLE_BAR_HEIGHT)
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .font_family(".SystemUIFont")
            .font_weight(FontWeight::BOLD)
            .text_color(theme.color_or("Label.foreground", 0xD1D3D9))
            .child(title)
    }

    fn render_left(&self, rows: Vec<Row>, left_width: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let text = theme.color_or("Tree.foreground", 0xD1D3D9);
        // `ALWAYS_PAINT_SELECTION_AS_FOCUSED`: the focused color while the window is active.
        let selection = if window.is_window_active() {
            theme.color_or("Tree.selectionBackground", 0x2A4371)
        } else {
            theme.color_or("Tree.selectionInactiveBackground", 0x33353B)
        };
        let ring = theme.color_or("Component.borderColor", 0x40434A);
        let family = theme.ui_font_family.clone();
        let metrics = FontMetrics::new(&family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let bold_metrics = FontMetrics::new(&family, theme.ui_font_size, FontWeight::SEMIBOLD, cx);
        let no_hits = rows.is_empty();
        let has_filter = !self.search.read(cx).text().is_empty();
        let field_background = if no_hits {
            theme.color_or("SearchField.errorBackground", 0x56272B)
        } else {
            theme.color_or("TextField.background", 0x191A1C)
        };
        self.search.update(cx, |field, cx| {
            let theme = cx.theme();
            field.set_style(TextFieldStyle {
                font: jolt_ui::fonts::ui_font(&theme.ui_font_family),
                font_size: theme.ui_font_size,
                color: theme.color_or("TextField.foreground", 0xD1D3D9),
                placeholder_color: theme.color_or("TextField.inactiveForeground", 0x73767C),
                selection: theme.color_or("TextField.selectionBackground", 0x2A4371),
                caret: theme.color_or("TextField.caretForeground", 0xBBBBBB),
                top_aligned: false,
                placeholder_only_focused: true,
            })
        });

        let selected = self.selected;
        let bar_shown = {
            let range = self.tree_scrollbar.read(cx).range().get();
            range.content > range.viewport
        };
        let tree = div()
            .id("settings-tree")
            .key_context("SettingsTree")
            .track_focus(&self.tree_focus)
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.move_selection(false, cx)))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.move_selection(true, cx)))
            .on_action(cx.listener(|this, _: &Collapse, _, cx| {
                let id = this.selected;
                if this.expanded.contains(id) {
                    this.toggle(id, cx);
                } else if let Some(parent) = this.path(id).iter().rev().nth(1).map(|node| node.id) {
                    this.select(parent, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Expand, _, cx| {
                let id = this.selected;
                let children = this.node(id).is_some_and(|node| !node.children.is_empty());
                if children && !this.expanded.contains(id) {
                    this.toggle(id, cx);
                } else if let Some(child) = this.node(id).and_then(|node| node.children.first()).map(|node| node.id) {
                    this.select(child, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleRow, _, cx| {
                let id = this.selected;
                this.toggle(id, cx);
            }))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.tree_scroll)
            .when(self.tree_scrollbar.read(cx).takes_space(cx), |tree| tree.pr(scrollbar::THICKNESS))
            .children(rows.into_iter().map(|row| {
                let id = row.id;
                let x = MARGIN + INDENT * (row.depth - 1) as f32;
                let (weight, metrics) =
                    if row.depth == 1 { (FontWeight::SEMIBOLD, &bold_metrics) } else { (FontWeight::NORMAL, &metrics) };
                let baseline = 2 + metrics.colored_component_baseline(LABEL_HEIGHT);
                let mut item = div()
                    .id(SharedString::from(id))
                    .relative()
                    .h(px(ROW_HEIGHT))
                    .w_full()
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.focus(&this.tree_focus, cx);
                        this.select(id, cx);
                        if event.click_count == 2 {
                            this.toggle(id, cx);
                        }
                    }));
                if id == selected {
                    item = item.bg(selection);
                }
                if row.has_children {
                    let chevron = if row.expanded { "expui/general/chevronDown.svg" } else { "expui/general/chevronRight.svg" };
                    item = item.child(
                        div()
                            .id(SharedString::from(format!("{id}-chevron")))
                            .absolute()
                            .left(px(x + RENDERER_INSET))
                            .top(px(2. + ((LABEL_HEIGHT - 16) / 2) as f32))
                            .size(px(16.))
                            .child(icon(chevron))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle(id, cx);
                            })),
                    );
                }
                if row.project_level {
                    // `AllIcons.General.ProjectConfigurable`, 10 pixels from the right edge.
                    item = item.child(
                        div()
                            .absolute()
                            .right(px(RENDERER_INSET))
                            .top(px(2. + ((LABEL_HEIGHT - 9) / 2) as f32))
                            .size(px(9.))
                            .child(icon("expui/general/projectConfigurable.svg").size(px(9.))),
                    );
                }
                item.child(text_at(x + RENDERER_INSET + 16. + ICON_GAP + 1., baseline, row.name, weight, text, metrics, cx))
            }));

        div()
            .w(px(left_width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .child(
                // The search field (`SearchTextField` with history): its ring inside 3 pixels.
                div().h(px(SEARCH_STRIP)).flex_none().pt(px(7.)).px(px(5.)).child(
                    div()
                        .relative()
                        .h(px(34.))
                        .child(div().absolute().inset(px(3.)).rounded(px(4.)).border_1().border_color(ring).bg(field_background))
                        .child(div().absolute().left(px(9.)).top(px(9.)).child(icon("expui/inline/searchHistory.svg")))
                        // With text, the clear icon at the right (`TextFieldWithPopupHandlerUI`), 2
                        // pixels after the text, a pixel further out than the search icon is at
                        // the left (measured against the reference build).
                        .child(
                            div()
                                .absolute()
                                .left(px(33.))
                                .right(px(if has_filter { 8. + 16. + 2. } else { 9. }))
                                .top(px(3.))
                                .bottom(px(3.))
                                .child(self.search.clone()),
                        )
                        .when(has_filter, |field| {
                            field.child(
                                div()
                                    .id("clear-filter")
                                    .group("clear-filter")
                                    .absolute()
                                    .right(px(8.))
                                    .top(px(9.))
                                    .size(px(16.))
                                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.search.update(cx, |field, cx| field.set_text("", cx));
                                    }))
                                    .child(div().absolute().group_hover("clear-filter", |icon| icon.invisible()).child(icon("expui/general/closeSmall.svg")))
                                    .child(div().absolute().invisible().group_hover("clear-filter", |icon| icon.visible()).child(icon("expui/general/closeSmallHovered.svg"))),
                            )
                        }),
                ),
            )
            .child(
                scrollbar::vertical_pane(tree, &self.tree_scroll, &self.tree_scrollbar, cx)
                    .flex_1()
                    .min_h_0()
                    // The rows' minimum width counts the bar once it shows, so render again
                    // when it starts or stops showing.
                    .child({
                        let range = self.tree_scrollbar.read(cx).range();
                        let shown = bar_shown;
                        let dialog = cx.weak_entity();
                        canvas(
                            |_, _, _| {},
                            move |_, _, window, _| {
                                let range = range.get();
                                if (range.content > range.viewport) != shown {
                                    let dialog = dialog.clone();
                                    window.on_next_frame(move |_, cx| {
                                        dialog.update(cx, |_, cx| cx.notify()).ok();
                                    });
                                }
                            },
                        )
                        .absolute()
                        .size_full()
                    }),
            )
    }

    /// The spotlight's overlay over the page (`GlassPanel.paintSpotlight`). The first time it
    /// lights an option on a page, the page scrolls to center it (`SpotlightPainter.center`).
    fn render_spotlight(&self, holes: Rc<RefCell<Vec<Bounds<Pixels>>>>, background: gpui::Hsla, cx: &App) -> impl IntoElement {
        let (overlay, border) = crate::spotlight::colors(background, cx);
        let scroll = self.page_scroll.clone();
        let allow_scroll = self.spotlight_scrolls.clone();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let holes = holes.borrow();
                if let Some(first) = holes.first()
                    && allow_scroll.get()
                {
                    allow_scroll.set(false);
                    let offset = scroll.offset();
                    let center = first.center().y - bounds.top() - offset.y;
                    let target = (center - bounds.size.height / 2.).clamp(px(0.), scroll.max_offset().y.max(px(0.)));
                    if target != -offset.y {
                        scroll.set_offset(point(offset.x, -target));
                        window.refresh();
                        return;
                    }
                }
                crate::spotlight::paint(bounds, &holes, overlay, border, window);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// `ConfigurableEditorBanner`: bold breadcrumbs of the selected page, and the history and pin
    /// buttons.
    fn render_banner(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let color = theme.color_or("Label.foreground", 0xD1D3D9);
        let family = theme.ui_font_family.clone();
        let size = theme.ui_font_size;
        let metrics = FontMetrics::new(&family, size, FontWeight::SEMIBOLD, cx);
        let bold = gpui::Font { weight: FontWeight::SEMIBOLD, ..jolt_ui::fonts::ui_font(&family) };
        // `Breadcrumbs`: each crumb's text 5 pixels into it and 5 into its painted bounds; 14
        // pixels from a text's end to the separator's tip and 10 from there to the next text.
        let baseline = 5 + 3 + metrics.ascent;
        let mut banner = div().relative().h(px(BANNER_HEIGHT)).flex_none().w_full();
        let mut x = 16.;
        let mut separators = Vec::new();
        for (index, node) in self.path(self.selected).into_iter().enumerate() {
            if index > 0 {
                separators.push(x + 14.);
                x += 14. + 10.;
            }
            let text_width = f32::from(java_string_width(&node.name, &bold, size, window));
            banner = banner.child(text_at(x, baseline, node.name.clone(), FontWeight::SEMIBOLD, color, &metrics, cx));
            x += text_width;
        }
        // "Revert changes" (an `ActionLink`), after the breadcrumbs while the page is modified;
        // each crumb ends 14 pixels after its text.
        if let Some(page) = self.pages.get(self.selected)
            && page.is_modified(cx)
        {
            let link = theme.color_or("Link.activeForeground", 0x71A1FE);
            let regular = FontMetrics::new(&family, size, FontWeight::NORMAL, cx);
            let id = self.selected;
            banner = banner.child(
                text_at(x + 14. + 1., 5 + 3 + regular.ascent, "Revert changes", FontWeight::NORMAL, link, &regular, cx)
                    .id("revert")
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(page) = this.pages.get(id) {
                            page.reset(cx);
                        }
                    })),
            );
        }
        // The separator: a polyline from (tip - 9, 0) to (tip, h / 2) to (tip - 9, h), clipped to
        // its last two pixels, which leaves a small chevron.
        banner = banner.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let top = f32::from(bounds.origin.y) + 5.;
                    for tip in &separators {
                        let tip = f32::from(bounds.origin.x) + tip;
                        let clip = gpui::Bounds::from_corners(point(px(tip - 2.), px(top)), point(px(tip + 1.), px(top + 23.)));
                        let mut path = gpui::PathBuilder::stroke(px(1.));
                        path.move_to(point(px(tip - 9.), px(top)));
                        path.line_to(point(px(tip), px(top + 11.5)));
                        path.line_to(point(px(tip - 9.), px(top + 23.)));
                        if let Ok(path) = path.build() {
                            window.with_content_mask(Some(gpui::ContentMask { bounds: clip }), |window| window.paint_path(path, color));
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        // The toolbar: Back, Forward and the pin, which shows the window floats.
        let hover = theme.color_or("ActionButton.hoverBackground", 0x393B40);
        let pressed = theme.color_or("ActionButton.pressedBackground", 0x43454A);
        let buttons: [(&str, &str, bool, Option<bool>); 3] = [
            ("back", "expui/general/left.svg", self.can_go(true), Some(true)),
            ("forward", "expui/general/right.svg", self.can_go(false), Some(false)),
            ("pin", "expui/general/pin.svg", true, None),
        ];
        let mut toolbar = div().absolute().right_0().top_0().w(px(TOOLBAR_WIDTH)).h(px(BANNER_HEIGHT));
        for (index, (id, path, enabled, back)) in buttons.into_iter().enumerate() {
            let selected = back.is_none();
            let mut look = div().absolute().left(px(2.)).top(px(1.)).size(px(22.)).rounded(px(4.));
            if selected {
                look = look.bg(pressed);
            } else if enabled {
                look = look.group_hover(id, move |style| style.bg(hover));
            }
            let mut button = div()
                .id(id)
                .group(id)
                .absolute()
                .left(px(7. + 26. * index as f32))
                .top(px(5.))
                .w(px(26.))
                .h(px(24.))
                .child(look)
                .child(div().absolute().left(px(5.)).top(px(4.)).child(icon(path).disabled(!enabled)));
            if let Some(back) = back
                && enabled
            {
                button = button.on_click(cx.listener(move |this, _, _, cx| this.go(back, cx)));
            }
            toolbar = toolbar.child(button);
        }
        banner.child(toolbar)
    }

    /// The selected page: a group's description and links to its children
    /// (`ConfigurablesListPanel`); pages not ported yet are empty.
    fn render_page(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let link = theme.color_or("Link.activeForeground", 0x71A1FE);
        let text = theme.color_or("Label.foreground", 0xD1D3D9);
        // Lines are the font's height apart, as Swing's labels set them.
        let line_height = px(FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx).height as f32);
        if let Some(page) = self.pages.get(self.selected) {
            page.set_width(width - 2. * PAGE_SIDE, cx);
            let view = page.view();
            return match page.margin() {
                crate::pages::Margin::None => div().size_full().child(view),
                crate::pages::Margin::Dsl => div().pt(px(5.)).px(px(PAGE_SIDE)).pb(px(10.)).child(view),
            };
        }
        let mut page = div().pt(px(PAGE_TOP)).px(px(PAGE_SIDE)).pb(px(16.)).flex().flex_col();
        let Some(node) = self.node(self.selected) else { return page };
        if node.is_group {
            if let Some(description) = &node.description {
                page = page.child(
                    div()
                        .w(px(width - 2. * PAGE_SIDE))
                        .pb(px(DESCRIPTION_GAP))
                        .line_height(line_height)
                        .text_color(text)
                        .child(description.clone()),
                );
            }
            let links = node.children.iter().map(|child| {
                let id = child.id;
                div()
                    .id(SharedString::from(format!("link-{id}")))
                    .h(line_height)
                    .line_height(line_height)
                    // `ActionLink`'s focus insets: a pixel each side of the text.
                    .px(px(1.))
                    .mb(px(LINK_GAP))
                    .text_color(link)
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .child(child.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| this.select(id, cx)))
            });
            page = page.child(div().pl(px(LINK_INDENT)).flex().flex_col().items_start().children(links));
        }
        page
    }

    /// The help button at the left; Cancel, Apply and OK at the right, 6 pixels apart.
    fn render_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(BUTTON_PANEL - 1.))
            .w_full()
            .flex_none()
            .flex()
            .pt(px(8.))
            .px(px(12.))
            .child(div().pt(px(3.)).child(HelpButton::new("help")))
            .child(div().flex_1())
            .child(Button::new("cancel", "Cancel").on_click(|_, window, _| window.remove_window()))
            .child(div().w(px(6.)))
            .child(
                Button::new("apply", "Apply")
                    .enabled(self.is_modified(cx))
                    .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
            )
            .child(div().w(px(6.)))
            .child(
                Button::new("ok", "OK")
                    .default_button(true)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm(&Confirm, window, cx))),
            )
    }
}
