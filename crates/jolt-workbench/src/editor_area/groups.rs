// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/fileEditor/impl/EditorWindow.kt
// - platform/platform-impl/src/com/intellij/openapi/fileEditor/impl/EditorsSplitters.kt
// - platform/platform-api/src/com/intellij/openapi/ui/OnePixelDivider.java
// - platform/platform-impl/src/com/intellij/ide/actions/SplitAction.java
// - platform/platform-impl/src/com/intellij/ide/actions/PinActiveTabAction.java

use super::*;
use gpui::{Div, DragMoveEvent, relative};

pub(super) struct Groups {
    pub down: bool,
    pub ratio: f32,
    pub selected: [Option<PathBuf>; 2],
}
impl Default for Groups {
    fn default() -> Self {
        Self { down: false, ratio: 0.5, selected: Default::default() }
    }
}
pub(super) struct DragTab(pub usize);
struct Resize;
pub(super) struct DragImage;
impl Render for DragImage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}
impl EditorTab {
    pub(super) fn in_side(&self, side: bool) -> bool {
        self.side == side || self.twin.is_some()
    }
    pub(super) fn mirror(&mut self, window: &mut Window, cx: &mut Context<EditorArea>) {
        let TabContent::Editor(ed) = &self.content else { return };
        let other = EditorArea::build_content(Opened::Text(ed.read(cx).document().clone()), window, cx);
        if let TabContent::Editor(copy) = &other {
            copy.update(cx, |copy, cx| {
                copy.sync_document(ed, cx);
                copy.restore_viewport(ed.read(cx).viewport(), cx);
            });
        }
        self.twin = Some(other);
    }
}
impl EditorArea {
    pub(super) fn side(&self) -> bool {
        self.active.and_then(|i| self.tabs.get(i)).is_some_and(|t| t.side)
    }
    pub(super) fn selected(&self, side: bool) -> Option<usize> {
        if self.side() == side
            && let Some(i) = self.active.filter(|i| *i < self.tabs.len())
        {
            return Some(i);
        }
        let saved = &self.groups.selected[side as usize];
        self.tabs
            .iter()
            .position(|t| t.in_side(side) && Some(&t.path) == saved.as_ref())
            .or_else(|| self.tabs.iter().rposition(|t| t.in_side(side)))
    }
    pub(super) fn choose_side(&mut self, i: usize, side: bool) {
        if let Some(t) = self.tabs.get_mut(i)
            && t.side != side
            && let Some(other) = &mut t.twin
        {
            std::mem::swap(&mut t.content, other);
            t.side = side;
        }
    }
    pub(super) fn select_group(&mut self, i: usize) {
        if let Some(t) = self.tabs.get(i) {
            self.history.visit(&t.path);
            self.groups.selected[t.side as usize] = Some(t.path.clone());
            self.active = Some(i);
        }
    }
    pub(super) fn normalize_groups(&mut self) {
        if !self.tabs.iter().any(|t| t.in_side(false)) {
            for t in &mut self.tabs {
                t.side = false;
            }
            self.groups.selected.swap(0, 1);
        }
        if !self.split() {
            self.groups = Groups::default();
        }
    }
    pub(crate) fn split(&self) -> bool {
        self.tabs.iter().any(|t| t.in_side(true))
    }
    pub(crate) fn pinned(&self, i: usize) -> bool {
        self.tabs.get(i).is_some_and(|t| t.pinned)
    }
    pub(super) fn close_twin(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(t) = self.tabs.get_mut(i)
            && let Some(other) = t.twin.take()
        {
            t.content = other;
            t.side = !t.side;
            self.normalize_groups();
            self.activate(i, window, cx);
            return true;
        }
        false
    }
    pub(super) fn reorder(&mut self, from: usize, to: usize, side: bool, window: &mut Window, cx: &mut Context<Self>) {
        if from >= self.tabs.len() {
            return;
        }
        self.choose_side(from, side);
        let mut tab = self.tabs.remove(from);
        tab.side = side;
        tab.preview = false;
        let to = to.min(self.tabs.len());
        self.tabs.insert(to, tab);
        self.normalize_groups();
        self.activate(to, window, cx)
    }

    pub(crate) fn tab_action(&mut self, id: &str, i: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if i >= self.tabs.len() {
            return false;
        }
        let side = self.tabs[i].side;
        match id {
            "PinActiveEditorTab" => {
                self.tabs[i].preview = false;
                self.tabs[i].pinned ^= true;
            }
            "KeepTabOpen" => self.tabs[i].preview = false,
            "CloseAllUnpinnedEditors" => self.close_where(|_, _| true, window, cx),
            "SplitVertically"
            | "SplitHorizontally"
            | "OpenEditorInOppositeTabGroup"
            | "MoveTabRight"
            | "MoveTabDown"
            | "MoveEditorToOppositeTabGroup" => {
                let copy = matches!(id, "SplitVertically" | "SplitHorizontally" | "OpenEditorInOppositeTabGroup");
                if !self.split() {
                    self.groups.down = matches!(id, "SplitHorizontally" | "MoveTabDown");
                }
                self.tabs[i].preview = false;
                if copy {
                    self.select_group(i);
                    if self.tabs[i].twin.is_none() {
                        self.tabs[i].mirror(window, cx);
                    }
                    self.choose_side(i, !side);
                } else {
                    self.choose_side(i, !side);
                    self.tabs[i].twin = None;
                    self.tabs[i].side = !side;
                }
                self.normalize_groups();
                self.activate(i, window, cx);
            }
            "ChangeSplitOrientation" => self.groups.down ^= true,
            "Unsplit" | "UnsplitAll" => {
                for t in &mut self.tabs {
                    t.twin = None;
                    t.side = false;
                }
                self.groups = Groups::default();
                self.activate(i, window, cx);
            }
            "NextTab" | "PreviousTab" => {
                let n = self.tabs.len();
                let forward = id == "NextTab";
                if let Some(j) = (1..=n).map(|d| if forward { (i + d) % n } else { (i + n - d) % n }).find(|j| self.tabs[*j].in_side(side))
                {
                    self.choose_side(j, side);
                    self.activate(j, window, cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }
    pub(crate) fn active_tab_action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.active.is_some_and(|i| self.tab_action(id, i, window, cx))
    }
    fn pane(&self, side: bool, window: &Window, cx: &Context<Self>) -> Div {
        let selected = self.selected(side);
        let diff = self.comparison.as_ref().filter(|_| self.comparison_active && self.side() == side);
        let content = if let Some(diff) = diff {
            diff.clone().into_any_element()
        } else {
            match selected.map(|i| {
                let t = &self.tabs[i];
                if side == t.side { &t.content } else { t.twin.as_ref().unwrap() }
            }) {
                Some(TabContent::Editor(editor)) => editor.clone().into_any_element(),
                Some(TabContent::Notice(text)) => self.render_notice(text.clone(), cx).into_any_element(),
                None => self.render_empty(cx).into_any_element(),
            }
        };
        div().size_full().min_h_0().min_w_0().child(
            div()
                .id(("editor-group", side as usize))
                .flex()
                .flex_col()
                .size_full()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .when(!self.tabs.is_empty(), |d| d.child(self.render_tab_row(side, window, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(i) = selected
                                    && this.side() != side
                                {
                                    this.choose_side(i, side);
                                    this.select_group(i);
                                    this.comparison_active = false;
                                    cx.notify();
                                }
                            }),
                        )
                        .child(content),
                )
                .on_drop(cx.listener(move |this, drag: &DragTab, window, cx| this.reorder(drag.0, this.tabs.len(), side, window, cx))),
        )
    }
    pub(super) fn render_groups(&self, window: &Window, cx: &Context<Self>) -> Div {
        let first = self.pane(false, window, cx);
        if !self.split() {
            return first;
        }
        // EditorsSplitters.createSplitter uses OnePixelDivider. EditorWindow.split limits each pane to at least 10%.
        let down = self.groups.down;
        let ratio = relative(self.groups.ratio);
        let border = cx.theme().color_chain(&["EditorPane.splitBorder", "Component.borderColor"], 0x393B40);
        // OnePixelDivider.isInDragZone, registry key ide.splitter.mouseZone.
        let zone = px(6.);
        let handle = div()
            .id("editor-divider")
            .absolute()
            .when(down, |d| d.top(-zone).left_0().h(zone * 2.).w_full().cursor_row_resize())
            .when(!down, |d| d.left(-zone).top_0().w(zone * 2.).h_full().cursor_col_resize())
            .on_drag(Resize, |_, _, _, cx| cx.new(|_| DragImage));
        let divider = div()
            .relative()
            .flex_none()
            .bg(border)
            .when(down, |d| d.h(px(1.)).w_full())
            .when(!down, |d| d.w(px(1.)).h_full())
            .child(gpui::deferred(handle));
        div()
            .size_full()
            .flex()
            .when(down, |d| d.flex_col())
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Resize>, _, cx| {
                let delta = event.event.position - event.bounds.origin;
                let size = event.bounds.size;
                this.groups.ratio = if this.groups.down { delta.y / size.height } else { delta.x / size.width }.clamp(0.1, 0.9);
                cx.notify();
            }))
            .child(first.flex_none().when(down, |d| d.h(ratio)).when(!down, |d| d.w(ratio)))
            .child(divider)
            .child(self.pane(true, window, cx).flex_1())
    }
}
