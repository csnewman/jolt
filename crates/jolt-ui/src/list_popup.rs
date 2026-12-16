// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ui/popup/list/ListPopupImpl.java
// - platform/platform-impl/src/com/intellij/ui/popup/list/PopupListElementRenderer.java
// - platform/platform-api/src/com/intellij/openapi/ui/popup/util/PopupUtil.java (configListRendererFixedHeight)
// - platform/util/ui/src/com/intellij/ui/TitlePanel.java
// - platform/util/ui/src/com/intellij/util/ui/JBUI.java (CurrentTheme.Popup)

//! A list popup (`ListPopupImpl`, as `JBPopupFactory.createActionGroupPopup` makes them): a title
//! in its header, then rows of an icon, text and shortcut, with separators; the first enabled row
//! selected, the mouse and the arrows moving the selection, Enter or a click choosing it.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, div, point, px,
};

use crate::popup_menu::{fit, popup_frame};
use crate::text_metrics::java_string_width;
use crate::{ActiveTheme, FontMetrics, icon};

/// `List.rowHeight`, each row fixed at it (`configListRendererFixedHeight`).
const ROW_HEIGHT: f32 = 24.;
/// `Popup.Selection.leftRightInset` and `Popup.Selection.innerInsets` (0, 8): the selection's
/// distance to the list's sides, and the content's to the selection's.
const SELECTION_INSET: f32 = 8.;
const INNER_INSET: f32 = 8.;
const SELECTION_ARC: f32 = 8.;
/// The icon and the gap after it (`ActionsList.icon.gap` less 2).
const ICON_SIZE: f32 = 16.;
const ICON_GAP: f32 = 6. - 2.;
/// `Popup.separatorInsets` (4, 8): the line 4 down, 8 in from the sides, in a row 9 tall.
const SEPARATOR_HEIGHT: f32 = 9.;
const SEPARATOR_INSET_Y: f32 = 4.;
const SEPARATOR_INSET_X: f32 = 8.;
/// `Popup.Header.insets` (12, 10, 10, 10) around the title.
const HEADER_TOP: f32 = 12.;
const HEADER_BOTTOM: f32 = 10.;
const HEADER_SIDE: f32 = 10.;
/// `Popup.Body.bottomInsetNoAd`.
const BOTTOM_INSET: f32 = 8.;

/// An entry of the list.
#[derive(Clone, Debug)]
pub enum ListEntry {
    Item(ListItem),
    Separator,
}

#[derive(Clone, Debug)]
pub struct ListItem {
    pub id: SharedString,
    pub text: SharedString,
    pub shortcut: Option<SharedString>,
    pub icon: Option<SharedString>,
    pub enabled: bool,
}

impl ListItem {
    pub fn new(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self { id: id.into(), text: text.into(), shortcut: None, icon: None, enabled: true }
    }
}

/// Separators only between items.
fn tidy(entries: Vec<ListEntry>) -> Vec<ListEntry> {
    let mut out: Vec<ListEntry> = Vec::new();
    for entry in entries {
        if !matches!(entry, ListEntry::Separator) || matches!(out.last(), Some(ListEntry::Item(_))) {
            out.push(entry);
        }
    }
    if matches!(out.last(), Some(ListEntry::Separator)) {
        out.pop();
    }
    out
}

pub enum ListPopupEvent {
    Chosen(SharedString),
    Dismissed,
}

pub struct ListPopup {
    title: Option<SharedString>,
    entries: Vec<ListEntry>,
    selected: Option<usize>,
    /// Where it shows, in the window (`showInBestPositionFor`).
    position: Point<Pixels>,
    focus_handle: FocusHandle,
}

impl EventEmitter<ListPopupEvent> for ListPopup {}

impl Focusable for ListPopup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ListPopup {
    pub fn new(title: Option<SharedString>, entries: Vec<ListEntry>, position: Point<Pixels>, cx: &mut Context<Self>) -> Self {
        let entries = tidy(entries);
        let selected = entries.iter().position(|entry| matches!(entry, ListEntry::Item(item) if item.enabled));
        Self { title, entries, selected, position, focus_handle: cx.focus_handle() }
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(ListEntry::Item(item)) = self.entries.get(index)
            && item.enabled
        {
            cx.emit(ListPopupEvent::Chosen(item.id.clone()));
        }
    }

    /// The next selectable row down or up, wrapping (`ListScrollingUtil.moveDown`/`moveUp`).
    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let selectable: Vec<usize> =
            self.entries.iter().enumerate().filter(|(_, entry)| matches!(entry, ListEntry::Item(item) if item.enabled)).map(|(i, _)| i).collect();
        if selectable.is_empty() {
            return;
        }
        let position = self.selected.and_then(|selected| selectable.iter().position(|&i| i == selected));
        let next = match (position, down) {
            (None, _) => 0,
            (Some(p), true) => (p + 1) % selectable.len(),
            (Some(p), false) => (p + selectable.len() - 1) % selectable.len(),
        };
        self.selected = Some(selectable[next]);
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "down" => self.step(true, cx),
            "up" => self.step(false, cx),
            "enter" => {
                if let Some(index) = self.selected {
                    self.choose(index, cx);
                }
            }
            "escape" => cx.emit(ListPopupEvent::Dismissed),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The popup's size: the widest of the title and the rows, the header, the rows and the
    /// bottom inset (`pack`).
    fn size(&self, window: &Window, cx: &App) -> gpui::Size<f32> {
        let theme = cx.theme();
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let bold = gpui::Font { weight: FontWeight::BOLD, ..font.clone() };
        let size = theme.ui_font_size;
        let metrics = FontMetrics::new(&theme.ui_font_family, size, FontWeight::NORMAL, cx);
        let width_of = |text: &str, font: &gpui::Font| f32::from(java_string_width(text, font, size, window));
        let rows = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                ListEntry::Item(item) => Some(
                    SELECTION_INSET + INNER_INSET + ICON_SIZE + ICON_GAP + width_of(&item.text, &font)
                        + item.shortcut.as_ref().map_or(0., |shortcut| width_of(shortcut, &font))
                        + SELECTION_INSET
                        + SELECTION_INSET,
                ),
                ListEntry::Separator => None,
            })
            .fold(0., f32::max);
        let title = self.title.as_ref().map_or(0., |title| 2. * HEADER_SIDE + width_of(title, &bold));
        let header = if self.title.is_some() { HEADER_TOP + metrics.height as f32 + HEADER_BOTTOM } else { BOTTOM_INSET };
        let list: f32 =
            self.entries.iter().map(|entry| if matches!(entry, ListEntry::Separator) { SEPARATOR_HEIGHT } else { ROW_HEIGHT }).sum();
        gpui::size(rows.max(title).ceil(), header + list + BOTTOM_INSET)
    }
}

impl Render for ListPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = self.size(window, cx);
        let viewport = window.viewport_size();
        let origin = fit(
            point(f32::from(self.position.x), f32::from(self.position.y)),
            size,
            gpui::size(f32::from(viewport.width), f32::from(viewport.height)),
        );
        let theme = cx.theme();
        let background = theme.color_chain(&["Popup.background", "List.background"], 0x26282C);
        let foreground = theme.color_or("List.foreground", 0xD1D3D9);
        let disabled = theme.color_or("Label.disabledForeground", 0x4C4F56);
        let selection = theme.color_or("List.selectionBackground", 0x2A4371);
        let shortcut_color = theme.color_or("MenuItem.acceleratorForeground", 0x73767C);
        let separator = theme.color_or("Popup.separatorColor", 0x33353B);
        let title_color = theme.color_or("Label.foreground", 0xD1D3D9);
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let font_size = theme.ui_font_size;
        let metrics = FontMetrics::new(&theme.ui_font_family, font_size, FontWeight::NORMAL, cx);
        let baseline = metrics.label_baseline(0, ROW_HEIGHT as i32);
        let text = |text: SharedString, x: f32, color| {
            div()
                .absolute()
                .left(px(x))
                .top(metrics.top_for_baseline(baseline))
                .line_height(metrics.line_height())
                .whitespace_nowrap()
                .text_color(color)
                .child(text)
        };
        let width = size.width;
        let rows: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| match entry {
                ListEntry::Separator => div()
                    .relative()
                    .h(px(SEPARATOR_HEIGHT))
                    .w(px(width))
                    .child(
                        div()
                            .absolute()
                            .left(px(SEPARATOR_INSET_X))
                            .top(px(SEPARATOR_INSET_Y))
                            .w(px(width - 2. * SEPARATOR_INSET_X))
                            .h(px(1.))
                            .bg(separator),
                    )
                    .into_any_element(),
                ListEntry::Item(item) => {
                    let selected = self.selected == Some(index) && item.enabled;
                    let color = if item.enabled { foreground } else { disabled };
                    let content_x = SELECTION_INSET + INNER_INSET;
                    let text_x = content_x + ICON_SIZE + ICON_GAP;
                    div()
                        .id(("list-popup-item", index))
                        .relative()
                        .h(px(ROW_HEIGHT))
                        .w(px(width))
                        .when(selected, |row| {
                            row.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(px(SELECTION_INSET))
                                    .right(px(SELECTION_INSET))
                                    .rounded(px(SELECTION_ARC / 2.))
                                    .bg(selection),
                            )
                        })
                        .children(item.icon.clone().map(|path| {
                            div()
                                .absolute()
                                .left(px(content_x))
                                .top(px(((ROW_HEIGHT - ICON_SIZE) / 2.).floor()))
                                .child(icon(path).disabled(!item.enabled))
                        }))
                        .child(text(item.text.clone(), text_x, color))
                        .children(item.shortcut.clone().map(|shortcut| {
                            let shortcut_width = f32::from(java_string_width(&shortcut, &font, font_size, window));
                            text(shortcut, width - 2. * SELECTION_INSET - shortcut_width, shortcut_color)
                        }))
                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                            if this.selected != Some(index) {
                                this.selected = Some(index);
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx)))
                        .into_any_element()
                }
            })
            .collect();
        // The platform draws the window's border over the content's outer pixels.
        let (frame, border) = popup_frame(background, cx);
        let header = self.title.clone().map(|title| {
            // `TitlePanel`: the title in bold, centered, under the header's top inset.
            div()
                .h(px(HEADER_TOP + metrics.height as f32 + HEADER_BOTTOM))
                .w(px(width))
                .relative()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(metrics.top_for_baseline(HEADER_TOP as i32 + metrics.ascent))
                        .line_height(metrics.line_height())
                        .flex()
                        .justify_center()
                        .font_weight(FontWeight::BOLD)
                        .text_color(title_color)
                        .child(title),
                )
        });
        div()
            .track_focus(&self.focus_handle)
            .key_context("ListPopup")
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .relative()
            .child(
                div().absolute().left(px(origin.x)).top(px(origin.y)).child(
                    frame.w(px(width)).h(px(size.height)).font(font).text_size(font_size).child(
                        div()
                            .ml(px(-border))
                            .mt(px(-border))
                            .w(px(width))
                            .when_some(header, |list, header| list.child(header))
                            .when(self.title.is_none(), |list| list.pt(px(BOTTOM_INSET)))
                            .children(rows),
                    ),
                ),
            )
    }
}
