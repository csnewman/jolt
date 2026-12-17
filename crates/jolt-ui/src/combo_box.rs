// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaComboBoxUI.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaComboBoxRenderer.kt
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaJBPopupComboPopup.java
// - platform/platform-impl/src/com/intellij/ui/popup/list/LcrRowImpl.kt (the popup's rows)

//! A combo box (`DarculaComboBoxUI`): 34 pixels with 3 of focus room around a 28 pixel body, the
//! value 12 pixels in on the 21 pixel baseline, a chevron in the 31 pixel arrow area, and a popup
//! list (`DarculaJBPopupComboPopup`) below it whose text lines up with the value.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement, KeyBinding, MouseButton,
    ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, actions, anchored, deferred, div,
    px,
};

use crate::text_field::TextField;
use crate::text_metrics::java_string_width;
use crate::{ActiveTheme, FontMetrics, PerformAction};

pub const HEIGHT: f32 = 34.;
/// The focus room around the body (`DarculaComboBoxBorder`).
pub const INSETS: f32 = 3.;
/// `ComboBox.padding` (1, 9, 1, 6) inside the insets: the value starts 12 pixels in.
const VALUE_X: f32 = 12.;
/// The arrow area, `Component.arrowAreaWidth` 28 plus the inset.
const ARROW_WIDTH: f32 = 31.;
/// The popup's rows (`List.rowHeight`), its list insets, and its selection inset.
const POPUP_ROW: f32 = 24.;
const POPUP_INSET: f32 = 8.;
/// The popup sits 4 pixels left of the combo box so its text lines up with the value.
const POPUP_SHIFT: f32 = 4.;
/// The popup's text, 16 pixels from its edge.
const POPUP_TEXT_X: f32 = 16.;
/// An item's icon and the gap after it (`listCellRenderer`).
const ICON_SIZE: f32 = 16.;
/// `ComboBox.padding`'s top and bottom.
const PADDING_Y: f32 = 1.;
/// An editable combo box's editor: from the value's left to `ComboBox.padding`'s right before the
/// arrow area.
const EDITOR_RIGHT_PADDING: f32 = 6.;
/// An `EditorComboBoxEditor` (an `EditorTextField`, as `NameSuggestionsField` has): 8 pixels down
/// and a line tall, its text at 14, measured on the reference build until `EditorTextField` is
/// ported.
const EDITOR_TEXT_FIELD_TOP: f32 = 8.;
const EDITOR_TEXT_FIELD_BASELINE: i32 = 14;

/// The component an editable combo box edits its value in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditorKind {
    /// `BasicComboBoxEditor`'s borderless text field, a `ComboBox`'s own.
    TextField,
    /// `EditorComboBoxEditor`'s `EditorTextField`.
    EditorTextField,
}

actions!(combo_box, [SelectNext, SelectPrevious, SelectFirst, SelectLast, Confirm, Cancel, TogglePopup]);

/// `SimpleListCellRenderer`'s border: the list cells' paddings (`UIUtil.getListCellHPadding`, 7
/// outside the Mac and Windows 10 looks, and `getListCellVPadding`).
const SIMPLE_RENDERER_PADDING_X: f32 = 7.;
const SIMPLE_RENDERER_PADDING_Y: f32 = 1.;

/// The gap between a `listCellRenderer` row's texts (`LcrRowImpl.DEFAULT_GAP`).
const LCR_GAP: f32 = 6.;

/// The keys of a focused combo box (`BasicComboBoxUI`'s actions): Down opens the popup, or moves
/// down in it; Up moves up in it, or selects the previous item when it is closed; Space toggles
/// it; Enter chooses the item under the keyboard and Escape closes it, both going on to the
/// dialog when it is closed.
pub fn bind_keys(cx: &mut App) {
    let context = Some("ComboBox");
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, context),
        KeyBinding::new("up", SelectPrevious, context),
        KeyBinding::new("home", SelectFirst, context),
        KeyBinding::new("end", SelectLast, context),
        KeyBinding::new("enter", Confirm, context),
        KeyBinding::new("escape", Cancel, context),
        KeyBinding::new("space", TogglePopup, context),
    ]);
}

pub enum ComboBoxEvent {
    Changed(usize),
}

pub struct ComboBox {
    items: Vec<SharedString>,
    /// Grey text after an item (`SimpleColoredComponent` fragments), such as "Recommended".
    secondary: Vec<Option<SharedString>>,
    selected: usize,
    width: f32,
    enabled: bool,
    open: bool,
    hovered: Option<usize>,
    focus_handle: FocusHandle,
    /// Icons before the items, by index.
    icons: Vec<Option<SharedString>>,
    /// An editable combo box's editor (`ComboBox.setEditable`): its text is the value, and choosing
    /// an item puts the item in it.
    editor: Option<gpui::Entity<TextField>>,
    editor_kind: EditorKind,
    /// Items drawn by a `SimpleListCellRenderer`, a label inside the list cells' paddings, rather
    /// than a `listCellRenderer` row.
    simple_renderer: bool,
}

impl EventEmitter<ComboBoxEvent> for ComboBox {}

impl Focusable for ComboBox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.editor {
            Some(editor) => editor.focus_handle(cx),
            None => self.focus_handle.clone(),
        }
    }
}

impl ComboBox {
    pub fn new(items: Vec<SharedString>, selected: usize, cx: &mut Context<Self>) -> Self {
        Self {
            items,
            secondary: Vec::new(),
            selected,
            width: 0.,
            enabled: true,
            open: false,
            hovered: None,
            focus_handle: cx.focus_handle(),
            icons: Vec::new(),
            editor: None,
            editor_kind: EditorKind::TextField,
            simple_renderer: false,
        }
    }

    /// The items drawn by a `SimpleListCellRenderer` (`SimpleListCellRenderer.create`).
    pub fn set_simple_renderer(&mut self) {
        self.simple_renderer = true;
    }

    /// An editable combo box showing `text`, with `items` to choose from, edited in a text field
    /// (`ComboBox.setEditable`).
    pub fn editable(items: Vec<SharedString>, text: &str, cx: &mut Context<Self>) -> Self {
        Self::with_editor(items, text, EditorKind::TextField, cx)
    }

    /// An editable combo box edited in an `EditorTextField` (`EditorComboBoxEditor`).
    pub fn editable_in_editor(items: Vec<SharedString>, text: &str, cx: &mut Context<Self>) -> Self {
        Self::with_editor(items, text, EditorKind::EditorTextField, cx)
    }

    fn with_editor(items: Vec<SharedString>, text: &str, editor_kind: EditorKind, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut field = TextField::new(cx);
            field.set_text(text, cx);
            if editor_kind == EditorKind::EditorTextField {
                field.set_baseline(Some(EDITOR_TEXT_FIELD_BASELINE));
            }
            field
        });
        let selected = items.iter().position(|item| item.as_ref() == text).unwrap_or(0);
        Self { editor: Some(editor), editor_kind, ..Self::new(items, selected, cx) }
    }

    /// The editor of an editable combo box.
    pub fn editor(&self) -> Option<&gpui::Entity<TextField>> {
        self.editor.as_ref()
    }

    /// Icons to show before the items, by index.
    pub fn set_icons(&mut self, icons: Vec<Option<SharedString>>, cx: &mut Context<Self>) {
        self.icons = icons;
        cx.notify();
    }

    /// A fixed width; by default the box is as wide as its widest item needs.
    pub fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.enabled = enabled;
        self.open &= enabled;
        if let Some(editor) = &self.editor {
            editor.update(cx, |field, cx| field.set_enabled(enabled, cx));
        }
        cx.notify();
    }

    /// The items.
    pub fn items(&self) -> &[SharedString] {
        &self.items
    }

    /// Grey text to show after the items, by index.
    pub fn set_secondary(&mut self, secondary: Vec<Option<SharedString>>, cx: &mut Context<Self>) {
        self.secondary = secondary;
        cx.notify();
    }

    pub fn set_items(&mut self, items: Vec<SharedString>, selected: usize, cx: &mut Context<Self>) {
        self.items = items;
        self.selected = selected.min(self.items.len().saturating_sub(1));
        cx.notify();
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The value: an editable box's editor text, else the selected item.
    pub fn selected_text(&self, cx: &App) -> SharedString {
        match &self.editor {
            Some(editor) => SharedString::from(editor.read(cx).text().to_owned()),
            None => self.items.get(self.selected).cloned().unwrap_or_default(),
        }
    }

    pub fn set_selected(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.items.len() && index != self.selected {
            self.selected = index;
            cx.notify();
        }
    }

    /// The preferred width (`BasicComboBoxUI.getMinimumSize` with `DarculaComboBoxUI`): the
    /// renderer's widest item (`getDisplaySize`, a `listCellRenderer` row: the text, and a grey
    /// text after the row's 6 pixel gap) with the padding (`ComboBox.padding`, 9 left and 6 right),
    /// the insets (3 each side) and the arrow button (`Component.arrowAreaWidth` and the right
    /// inset); at least the minimum width (`ComboBox.minimumSize`, 49) with the left inset and the
    /// arrow button.
    pub fn preferred_width(&self, window: &Window, cx: &App) -> f32 {
        if self.width > 0. {
            return self.width;
        }
        if self.simple_renderer {
            return self.simple_renderer_width(window, cx);
        }
        let theme = cx.theme();
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let text = |text: &str| f32::from(java_string_width(text, &font, size, window));
        let display = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let icon = if self.icons.get(index).is_some_and(Option::is_some) { ICON_SIZE + LCR_GAP } else { 0. };
                icon + match self.secondary.get(index).cloned().flatten() {
                    Some(secondary) => text(item) + LCR_GAP + text(&secondary),
                    None => text(item),
                }
            })
            .fold(0., f32::max);
        let arrow_button = theme.int("Component.arrowAreaWidth", 23) as f32 + INSETS;
        (display + 9. + 6. + 2. * INSETS + arrow_button).max(49. + INSETS + arrow_button)
    }

    /// The preferred width with a `SimpleListCellRenderer` (`DarculaComboBoxUI.getSizeWithButton`
    /// over `BasicComboBoxUI.getMinimumSize`): the renderer's widest item, inside the list cells'
    /// paddings (`UIUtil.getListCellHPadding`, `getListCellVPadding`), with the combo's padding
    /// (`ComboBox.padding`, `getDisplaySize`), the insets and a square arrow button as wide as that
    /// is tall (`ComboBox.squareButton`), then the padding's left once more.
    fn simple_renderer_width(&self, window: &Window, cx: &App) -> f32 {
        let theme = cx.theme();
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let metrics = FontMetrics::new(&theme.ui_font_family, size, gpui::FontWeight::NORMAL, cx);
        let text = self.items.iter().map(|item| f32::from(java_string_width(item, &font, size, window))).fold(0., f32::max);
        let (cell_padding_x, cell_padding_y) = (SIMPLE_RENDERER_PADDING_X, SIMPLE_RENDERER_PADDING_Y);
        let (renderer_width, renderer_height) = (text + 2. * cell_padding_x, metrics.height as f32 + 2. * cell_padding_y);
        let padding = theme.insets("ComboBox.padding", jolt_theme::Insets::new(1, 9, 1, 6));
        let (pad_top, pad_left, pad_bottom, pad_right) =
            (f32::from(padding.top), f32::from(padding.left), f32::from(padding.bottom), f32::from(padding.right));
        let display_width = renderer_width + pad_left + pad_right;
        let display_height = renderer_height + pad_top + pad_bottom;
        display_width + 2. * INSETS + display_height + pad_left
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        self.hovered = Some(self.selected);
        cx.notify();
    }

    fn move_hover(&mut self, to: impl Fn(usize, usize) -> usize, cx: &mut Context<Self>) {
        let len = self.items.len();
        if len == 0 {
            return;
        }
        let from = self.hovered.unwrap_or(self.selected);
        self.hovered = Some(to(from, len).min(len - 1));
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.move_hover(|from, _| from + 1, cx);
        } else {
            self.open(cx);
        }
    }

    fn select_previous(&mut self, _: &SelectPrevious, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.move_hover(|from, _| from.saturating_sub(1), cx);
        } else if self.selected > 0 {
            self.choose(self.selected - 1, window, cx);
        }
    }

    fn select_first(&mut self, _: &SelectFirst, _: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.move_hover(|_, _| 0, cx);
        } else {
            cx.propagate();
        }
    }

    fn select_last(&mut self, _: &SelectLast, _: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.move_hover(|_, len| len - 1, cx);
        } else {
            cx.propagate();
        }
    }

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            let index = self.hovered.unwrap_or(self.selected);
            self.choose(index, window, cx);
        } else {
            cx.propagate();
        }
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn toggle_popup(&mut self, _: &TogglePopup, _: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.notify();
        } else {
            self.open(cx);
        }
    }

    /// The editor's keys (`BasicComboBoxUI`'s actions on an editable combo box): Down opens the
    /// popup or moves down in it, Up moves up in it; Enter and Escape choose or close while it is
    /// open, and otherwise go on to the dialog.
    fn perform(&mut self, action: &PerformAction, window: &mut Window, cx: &mut Context<Self>) {
        match action.id.as_ref() {
            "EditorDown" if self.open => self.move_hover(|from, _| from + 1, cx),
            "EditorDown" => self.open(cx),
            "EditorUp" if self.open => self.move_hover(|from, _| from.saturating_sub(1), cx),
            "EditorEnter" if self.open => {
                let index = self.hovered.unwrap_or(self.selected);
                self.choose(index, window, cx);
            }
            "EditorEscape" if self.open => {
                self.open = false;
                cx.notify();
            }
            _ => cx.propagate(),
        }
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        let focus = self.focus_handle(cx);
        window.focus(&focus, cx);
        if let (Some(editor), Some(item)) = (&self.editor, self.items.get(index)) {
            let item = item.clone();
            editor.update(cx, |field, cx| {
                field.set_text(&item, cx);
                field.move_to_end(cx);
            });
        }
        if index != self.selected {
            self.selected = index;
            cx.emit(ComboBoxEvent::Changed(index));
        }
        cx.notify();
    }
}

struct Colors {
    background: Hsla,
    border: Hsla,
    focus: Hsla,
    text: Hsla,
    popup_background: Hsla,
    popup_border: Hsla,
    selection: Hsla,
}

impl Render for ComboBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = self.preferred_width(window, cx);
        let theme = cx.theme();
        let editable = self.editor.is_some();
        let colors = Colors {
            // An editable box shows its editor's background (`DarculaComboBoxUI.paint`).
            background: if self.enabled && editable {
                theme.color_or("TextField.background", 0x191A1C)
            } else if self.enabled {
                theme.color_or("ComboBox.nonEditableBackground", 0x26282C)
            } else {
                theme.color_or("ComboBox.disabledBackground", 0x191A1C)
            },
            border: if self.enabled {
                theme.color_or("Component.borderColor", 0x40434A)
            } else {
                theme.color_or("Component.disabledBorderColor", 0x33353B)
            },
            focus: theme.color_or("Component.focusColor", 0x3871E1),
            text: if self.enabled {
                theme.color_or("ComboBox.foreground", 0xD1D3D9)
            } else {
                theme.color_or("ComboBox.disabledForeground", 0x4C4F56)
            },
            popup_background: theme.color_or("Popup.background", 0x26282C),
            popup_border: theme.color_or("Popup.borderColor", 0x33353B),
            selection: theme.color_or("List.selectionBackground", 0x2A4371),
        };
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let metrics = FontMetrics::new(&theme.ui_font_family, size, gpui::FontWeight::NORMAL, cx);
        let editor_focused = self.editor.as_ref().is_some_and(|editor| editor.read(cx).is_focused(window));
        let focused = self.enabled && (self.focus_handle.is_focused(window) || self.open || editor_focused);
        // The current value's renderer (a `JLabel`) fills `rectangleForCurrentValue`: inside the
        // insets and `ComboBox.padding` (1 above and below), its text centered as Swing centers.
        let value_baseline = metrics.label_baseline(INSETS as i32 + 1, (HEIGHT - 2. * INSETS) as i32 - 2);
        let popup_baseline = metrics.string_y(POPUP_ROW as i32);
        let grey = theme.color_or("Label.infoForeground", 0x73767C);
        // An item's grey text follows its text after `listCellRenderer`'s gap.
        let secondary_x = |index: usize, x: f32| -> Option<(SharedString, f32)> {
            let secondary = self.secondary.get(index).cloned().flatten()?;
            let item = self.items.get(index)?;
            Some((secondary, x + f32::from(java_string_width(item, &font, size, window)) + LCR_GAP))
        };
        let text = |text: SharedString, x: f32, baseline: i32, color: Hsla| {
            div()
                .absolute()
                .left(px(x))
                .top(metrics.top_for_baseline(baseline))
                .h(metrics.line_height())
                .line_height(metrics.line_height())
                .font(font.clone())
                .text_size(size)
                .text_color(color)
                .whitespace_nowrap()
                .child(text)
        };

        // The body: filled inside the ring (`DarculaNewUIUtil`), which is two pixels in the
        // focus color when focused.
        let ring = if focused {
            div().absolute().left(px(INSETS - 1.)).top(px(INSETS - 1.)).w(px(width - 2. * INSETS + 2.)).h(px(30.)).border_2().border_color(colors.focus)
        } else {
            div().absolute().left(px(INSETS)).top(px(INSETS)).w(px(width - 2. * INSETS)).h(px(28.)).border_1().border_color(colors.border)
        };
        let mut combo = div()
            .id("combo")
            .key_context("ComboBox")
            .track_focus(&self.focus_handle)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(HEIGHT))
            .child(div().absolute().left(px(INSETS)).top(px(INSETS)).w(px(width - 2. * INSETS)).h(px(28.)).rounded(px(4.)).bg(colors.background))
            .child(ring.rounded(px(4.)))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(width - ARROW_WIDTH))
                    .h(px(HEIGHT))
                    .overflow_hidden()
                    .map(|area| match &self.editor {
                        Some(editor) => {
                            // `DarculaComboBoxUI.layoutEditor`: `rectangleForCurrentValue` (inside the
                            // insets and `ComboBox.padding`), as tall as the editor prefers, which
                            // for a borderless text field is the font's height, and centered in it.
                            let (top, height) = match self.editor_kind {
                                EditorKind::TextField => {
                                    let rect_height = (HEIGHT - 2. * INSETS - 2. * PADDING_Y) as i32;
                                    let height = metrics.height.min(rect_height);
                                    // A text field as tall as its font draws its text at the
                                    // ascent (`FieldView.adjustAllocation`).
                                    let ascent = metrics.ascent;
                                    if editor.read(cx).baseline() != Some(ascent) {
                                        editor.update(cx, |field, _| field.set_baseline(Some(ascent)));
                                    }
                                    (INSETS + PADDING_Y + ((rect_height - height) / 2) as f32, px(height as f32))
                                }
                                EditorKind::EditorTextField => {
                                    (EDITOR_TEXT_FIELD_TOP, metrics.line_height().max(px(metrics.height as f32)))
                                }
                            };
                            area.child(
                                div()
                                    .absolute()
                                    .left(px(VALUE_X))
                                    .top(px(top))
                                    .w(px(width - ARROW_WIDTH - VALUE_X - EDITOR_RIGHT_PADDING))
                                    .h(height)
                                    .child(editor.clone()),
                            )
                        }
                        None => {
                            let icon = self.icons.get(self.selected).cloned().flatten();
                            let value_x = if icon.is_some() { VALUE_X + ICON_SIZE + LCR_GAP } else { VALUE_X };
                            area.children(icon.map(|icon| {
                                div()
                                    .absolute()
                                    .left(px(VALUE_X))
                                    .top(px((HEIGHT - ICON_SIZE) / 2.))
                                    .child(crate::icon(icon).disabled(!self.enabled))
                            }))
                            .child(text(self.items.get(self.selected).cloned().unwrap_or_default(), value_x, value_baseline, colors.text))
                            .children(secondary_x(self.selected, value_x).map(|(secondary, x)| {
                                text(secondary, x, value_baseline, if self.enabled { grey } else { colors.text })
                            }))
                        }
                    }),
            )
            // An editable box's arrow area is a button, divided from the editor by a line.
            .when(editable, |combo| {
                combo.child(div().absolute().left(px(width - ARROW_WIDTH)).top(px(INSETS)).w(px(1.)).h(px(28.)).bg(colors.border))
            })
            .child(
                div()
                    .absolute()
                    .left(px(width - 25.))
                    .top(px(10.))
                    .child(crate::icon("expui/general/chevronDown.svg").disabled(!self.enabled)),
            );
        if self.enabled {
            combo = combo
                .on_action(cx.listener(Self::select_next))
                .on_action(cx.listener(Self::select_previous))
                .on_action(cx.listener(Self::select_first))
                .on_action(cx.listener(Self::select_last))
                .on_action(cx.listener(Self::confirm))
                .on_action(cx.listener(Self::cancel))
                .on_action(cx.listener(Self::toggle_popup));
            let toggle = cx.listener(|this: &mut Self, _: &gpui::MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                let focus = this.focus_handle(cx);
                window.focus(&focus, cx);
                this.open = !this.open;
                this.hovered = Some(this.selected);
                cx.notify();
            });
            if editable {
                // The editor takes clicks on the value; the arrow button opens the popup.
                combo = combo.on_action(cx.listener(Self::perform)).child(
                    div()
                        .id("combo-arrow")
                        .absolute()
                        .left(px(width - ARROW_WIDTH))
                        .top_0()
                        .w(px(ARROW_WIDTH))
                        .h(px(HEIGHT))
                        .on_mouse_down(MouseButton::Left, toggle),
                );
            } else {
                combo = combo.on_mouse_down(MouseButton::Left, toggle);
            }
        }
        if self.open {
            let icon_width = |index: usize| if self.icons.get(index).is_some_and(Option::is_some) { ICON_SIZE + LCR_GAP } else { 0. };
            let widest = self
                .items
                .iter()
                .enumerate()
                .map(|(index, item)| icon_width(index) + f32::from(java_string_width(item, &font, size, window)))
                .fold(0., f32::max);
            let popup_width = (width + 2. * POPUP_SHIFT).max(widest + 2. * POPUP_TEXT_X);
            let hovered = self.hovered.unwrap_or(self.selected);
            let rows = self.items.clone().into_iter().enumerate().map(|(index, item)| {
                let mut row = div()
                    .id(("combo-item", index))
                    .relative()
                    .h(px(POPUP_ROW))
                    .w_full()
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.hovered != Some(index) {
                            this.hovered = Some(index);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(index, window, cx)));
                if index == hovered {
                    row = row.child(
                        div()
                            .absolute()
                            .left(px(POPUP_INSET))
                            .right(px(POPUP_INSET))
                            .top_0()
                            .bottom_0()
                            .rounded(px(4.))
                            .bg(colors.selection),
                    );
                }
                let icon = self.icons.get(index).cloned().flatten();
                let text_x = if icon.is_some() { POPUP_TEXT_X + ICON_SIZE + LCR_GAP } else { POPUP_TEXT_X };
                row.children(icon.map(|icon| {
                    div().absolute().left(px(POPUP_TEXT_X)).top(px((POPUP_ROW - ICON_SIZE) / 2.)).child(crate::icon(icon))
                }))
                .child(text(item, text_x, popup_baseline, colors.text))
                .children(secondary_x(index, text_x).map(|(secondary, x)| text(secondary, x, popup_baseline, grey)))
            });
            let popup = div()
                .id("combo-popup")
                .occlude()
                .w(px(popup_width))
                .py(px(POPUP_INSET))
                .bg(colors.popup_background)
                .border_1()
                .border_color(colors.popup_border)
                .rounded(px(8.))
                .children(rows)
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.open = false;
                    cx.notify();
                }));
            combo = combo.child(
                div()
                    .absolute()
                    .left(px(-POPUP_SHIFT))
                    .top(px(HEIGHT))
                    .child(deferred(anchored().child(popup)).with_priority(1)),
            );
        }
        combo
    }
}
