// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/toolWindow/ToolWindowPane.kt (the layout)
// - platform/platform-impl/src/com/intellij/openapi/application/impl/islands/IslandsUICustomization.kt

//! The IDE frame of one project window.
//!
//! ```text
//! ┌──────────────────────── main toolbar ─────────────────────────┐
//! │stripe│ left island │      editor island       │ right │stripe│
//! │      ├─────────────┴──── bottom island ──────────┴───────┤      │
//! └──────────────────────── status bar ───────────────────────────┘
//! ```
//!
//! As in IntelliJ's default (non-widescreen) layout, the bottom tool window spans the full width
//! between the stripes. With the Islands theme every area is a rounded "island" on the window
//! background.

use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, DragMoveEvent, Empty, Entity, Focusable as _,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use jolt_ui::current_theme::{islands, status_bar, tool_window, window as window_theme};
use jolt_ui::icons::general;
use jolt_ui::{ActionButton, ActiveTheme, Theme, icon, separator};

use crate::editor_area::EditorArea;
use crate::main_toolbar::{self, MainToolbarModel};
use crate::project_view::{OpenFile, ProjectView};
use crate::tool_window::{self as layout, Anchor, ToolWindowInfo};

pub struct Workbench {
    toolbar: MainToolbarModel,
    tool_windows: Vec<ToolWindowInfo>,
    project_view: Entity<ProjectView>,
    editors: Entity<EditorArea>,
    left_width: Pixels,
    right_width: Pixels,
    bottom_height: Pixels,
    _subscriptions: Vec<Subscription>,
}

impl Workbench {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project_name: SharedString = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string())
            .into();
        let project_view = cx.new(|cx| ProjectView::new(root.clone(), cx));
        let editors = cx.new(|cx| EditorArea::new(root.clone(), cx));

        let subscription = cx.subscribe_in(&project_view, window, |this, _, event: &OpenFile, window, cx| {
            this.editors.update(cx, |editors, cx| editors.open(event.0.clone(), window, cx));
            cx.notify();
        });
        let editors_changed = cx.observe(&editors, |_, _, cx| cx.notify());
        project_view.focus_handle(cx).focus(window, cx);

        Self {
            toolbar: MainToolbarModel { project_name, branch: current_branch(&root).map(Into::into) },
            tool_windows: layout::default_layout(),
            project_view,
            editors,
            left_width: px(320.),
            right_width: px(320.),
            bottom_height: px(260.),
            _subscriptions: vec![subscription, editors_changed],
        }
    }

    /// Opens `path` in the editor area.
    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.editors.update(cx, |editors, cx| editors.open(path, window, cx));
        cx.notify();
    }

    /// Shows a tool window and hides the one sharing its place, or hides it if it is showing.
    fn toggle_tool_window(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(target) = self.tool_windows.iter().find(|tw| tw.id == id).cloned() else { return };
        for tw in &mut self.tool_windows {
            if tw.id == id {
                tw.visible = !tw.visible;
            } else if tw.anchor == target.anchor && tw.split == target.split {
                tw.visible = false;
            }
        }
        cx.notify();
    }

    fn visible(&self, anchor: Anchor) -> Vec<&ToolWindowInfo> {
        let mut visible: Vec<&ToolWindowInfo> =
            self.tool_windows.iter().filter(|tw| tw.anchor == anchor && tw.visible).collect();
        visible.sort_by_key(|tw| tw.split);
        visible
    }

    fn render_stripe(&self, side: Anchor, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        // The left stripe also holds the bottom tool windows; split bottom ones go right.
        let (top_anchor, bottom_split) = match side {
            Anchor::Left => (Anchor::Left, false),
            _ => (Anchor::Right, true),
        };
        let top: Vec<_> = self.tool_windows.iter().filter(|tw| tw.anchor == top_anchor && !tw.split).collect();
        let top_split: Vec<_> = self.tool_windows.iter().filter(|tw| tw.anchor == top_anchor && tw.split).collect();
        let bottom: Vec<_> =
            self.tool_windows.iter().filter(|tw| tw.anchor == Anchor::Bottom && tw.split == bottom_split).collect();

        let cell = tool_window::stripe::button_size(theme);
        div()
            .w(cell)
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(tool_window::stripe::background(theme))
            .children(top.into_iter().map(|tw| self.stripe_button(tw, theme, cx)))
            .when(!top_split.is_empty(), |d| {
                d.child(
                    div().px(px(10.)).py(px(4.)).child(separator(tool_window::stripe::separator(theme), false)),
                )
            })
            .children(top_split.into_iter().map(|tw| self.stripe_button(tw, theme, cx)))
            .child(div().flex_1())
            .children(bottom.into_iter().map(|tw| self.stripe_button(tw, theme, cx)))
    }

    fn stripe_button(&self, tw: &ToolWindowInfo, theme: &Theme, cx: &Context<Self>) -> impl IntoElement + use<> {
        let cell = tool_window::stripe::button_size(theme);
        let padding = tool_window::stripe::icon_padding(theme);
        let id = tw.id;
        div().size(cell).flex_none().p(padding).child(
            ActionButton::new(SharedString::from(format!("stripe-{id}")), tw.icon)
                .size(cell - padding * 2.)
                .icon_size(tool_window::stripe::icon_size(theme))
                .radius(tool_window::stripe::button_radius(theme))
                .hover_background(tool_window::stripe::button_hover_background(theme))
                .selected(
                    tw.visible,
                    tool_window::stripe::button_selected_background(theme),
                    tool_window::stripe::button_selected_foreground(theme),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_tool_window(id, cx))),
        )
    }

    /// A tool window: header with title and actions over its content.
    fn render_tool_window(&self, tw: &ToolWindowInfo, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let label_insets = tool_window::header_label_insets(theme);
        let id = tw.id;
        let is_project = id == layout::PROJECT;

        let header = div()
            .h(tool_window::header_height(theme))
            .flex_none()
            .flex()
            .items_center()
            .pl(label_insets.left)
            .pr(px(6.))
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tool_window::header_foreground(theme))
                    .child(tw.title.clone())
                    .when(is_project, |d| d.child(icon(general::CHEVRON_DOWN))),
            )
            .child(div().flex_1())
            .when(is_project, |d| {
                d.child(ActionButton::new("project-locate", general::LOCATE))
                    .child(ActionButton::new("project-expand", general::EXPAND_ALL))
                    .child(ActionButton::new("project-collapse", general::COLLAPSE_ALL))
            })
            .child(ActionButton::new(SharedString::from(format!("{id}-options")), general::MORE_VERTICAL))
            .child(
                ActionButton::new(SharedString::from(format!("{id}-hide")), general::HIDE)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_tool_window(id, cx))),
            );

        let content = if is_project {
            self.project_view.clone().into_any_element()
        } else {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(window_theme::info_foreground(theme))
                .child(tw.empty_text.clone())
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().child(content))
            .into_any_element()
    }

    /// The tool windows docked at `anchor`, stacked when one is split.
    fn render_docked(&self, anchor: Anchor, cx: &Context<Self>) -> Option<Div> {
        let visible = self.visible(anchor);
        if visible.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let mut column = div().flex().flex_col().flex_none();
        column = match anchor {
            Anchor::Left => column.w(self.left_width).h_full(),
            Anchor::Right => column.w(self.right_width).h_full(),
            Anchor::Bottom => column.h(self.bottom_height).w_full(),
        };
        let islands: Vec<AnyElement> = visible
            .into_iter()
            .map(|tw| island(theme).flex_1().min_h_0().child(self.render_tool_window(tw, cx)).into_any_element())
            .collect();
        Some(column.children(islands))
    }

    /// Resizes the docked area whose divider is dragged, keeping room for the editor.
    fn drag_divider(&mut self, event: &DragMoveEvent<DraggedDivider>, window: &mut Window, cx: &mut Context<Self>) {
        let anchor = event.drag(cx).0;
        let theme = cx.theme();
        let position = event.event.position;
        let viewport = window.viewport_size();
        let stripe = tool_window::stripe::button_size(theme);
        let min = px(120.);
        match anchor {
            Anchor::Left => {
                let max = viewport.width - stripe * 2. - self.right_width - px(200.);
                self.left_width = (position.x - stripe).min(max).max(min);
            }
            Anchor::Right => {
                let max = viewport.width - stripe * 2. - self.left_width - px(200.);
                self.right_width = (viewport.width - stripe - position.x).min(max).max(min);
            }
            Anchor::Bottom => {
                let bottom = viewport.height - status_bar::height(theme);
                let max = viewport.height - status_bar::height(theme) - px(200.);
                self.bottom_height = (bottom - position.y).min(max).max(min);
            }
        }
        cx.notify();
    }

    fn render_status_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let foreground = status_bar::breadcrumbs_foreground(theme);
        let mut crumbs: Vec<SharedString> = vec![self.toolbar.project_name.clone()];
        let active_path = self.editors.read(cx).active_path().map(|path| path.to_path_buf());
        if let Some(path) = &active_path {
            crumbs.extend(path.iter().map(|part| SharedString::from(part.to_string_lossy().into_owned())));
        }
        let last = crumbs.len() - 1;

        let widget = |id: &'static str, text: &'static str| {
            let hover = status_bar::widget_hover_background(theme);
            let hover_fg = status_bar::widget_hover_foreground(theme);
            div()
                .id(id)
                .h(px(22.))
                .px(px(6.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .text_color(status_bar::widget_foreground(theme))
                .hover(move |s| s.bg(hover).text_color(hover_fg))
                .child(text)
        };

        div()
            .h(status_bar::height(theme))
            .flex_none()
            .flex()
            .items_center()
            .px(px(10.))
            .bg(status_bar::background(theme))
            .text_color(foreground)
            .children(crumbs.into_iter().enumerate().flat_map(|(index, crumb)| {
                let item = div().px(px(2.)).child(crumb).into_any_element();
                if index < last {
                    vec![item, icon(general::CHEVRON_RIGHT).into_any_element()]
                } else {
                    vec![item]
                }
            }))
            .child(div().flex_1())
            .when(active_path.is_some(), |d| {
                d.gap(px(2.))
                    .child(widget("caret", "1:1"))
                    .child(widget("line-separator", "LF"))
                    .child(widget("encoding", "UTF-8"))
                    .child(widget("indent", "4 spaces"))
            })
    }
}

/// The divider being dragged, by the docked area it resizes.
#[derive(Clone, Copy)]
struct DraggedDivider(Anchor);

/// gpui draws a view under the cursor while dragging; dividers show nothing.
struct DividerDrag;

impl Render for DividerDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// The handle between a docked area and the editor: it lies over the gap between the two islands
/// (`ManyIslandDivider`), so it takes no space of its own.
fn divider(anchor: Anchor, gap: Pixels) -> impl IntoElement {
    let handle = div()
        .id(SharedString::from(format!("divider-{anchor:?}")))
        .absolute()
        .on_drag(DraggedDivider(anchor), |_, _, _, cx| cx.new(|_| DividerDrag));
    if anchor == Anchor::Bottom {
        div()
            .h(px(0.))
            .w_full()
            .flex_none()
            .relative()
            .child(handle.left_0().top(-gap).h(gap * 2.).w_full().cursor_row_resize())
    } else {
        div()
            .w(px(0.))
            .h_full()
            .flex_none()
            .relative()
            .child(handle.top_0().left(-gap).w(gap * 2.).h_full().cursor_col_resize())
    }
}

/// A rounded panel on the window background (`IslandsUICustomization.paintIslandAreaRaw`).
fn island(theme: &Theme) -> Div {
    div()
        .m(islands::margin(theme))
        .rounded(islands::radius(theme))
        .border_1()
        .border_color(islands::border_color(theme))
        .bg(tool_window::background(theme))
        .overflow_hidden()
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cx: &Context<Self> = cx;
        let theme = cx.theme();
        let background = window_theme::background(theme);
        let font_family = theme.ui_font_family.clone();
        let font_size = theme.ui_font_size;
        let foreground = window_theme::foreground(theme);

        let toolbar = main_toolbar::render(&self.toolbar, window, cx);
        let left = self.render_docked(Anchor::Left, cx);
        let right = self.render_docked(Anchor::Right, cx);
        let bottom = self.render_docked(Anchor::Bottom, cx);
        let editor = island(cx.theme()).flex_1().min_w_0().h_full().child(self.editors.clone());
        let gap = islands::margin(cx.theme());
        let left_divider = left.is_some().then(|| divider(Anchor::Left, gap));
        let right_divider = right.is_some().then(|| divider(Anchor::Right, gap));
        let bottom_divider = bottom.is_some().then(|| divider(Anchor::Bottom, gap));

        div()
            .id("workbench")
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .on_drag_move(cx.listener(Self::drag_divider))
            .font_family(font_family)
            .text_size(font_size)
            .text_color(foreground)
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_stripe(Anchor::Left, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_h_0()
                                    .children(left)
                                    .children(left_divider)
                                    .child(editor)
                                    .children(right_divider)
                                    .children(right),
                            )
                            .children(bottom_divider)
                            .children(bottom),
                    )
                    .child(self.render_stripe(Anchor::Right, cx)),
            )
            .child(self.render_status_bar(cx))
    }
}

/// The checked-out branch, read from `.git/HEAD`.
fn current_branch(root: &std::path::Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git/HEAD")).ok()?;
    match head.trim().strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_owned()),
        None => Some(head.trim().chars().take(8).collect()),
    }
}

