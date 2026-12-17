// Copyright 2000-2024 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/ui/GitTagDialog.java
// - plugins/git4idea/backend/src/ui/GitReferenceValidator.java
// - plugins/git4idea/backend/src/ui/GitUIUtil.java (setupRootChooser)

//! The Tag dialog (`GitTagDialog`), a GUI Designer form: the repository and its current branch,
//! the tag's name, whether to force it over an existing tag, the commit to tag (checked by
//! Validate) and a message, which makes the tag annotated. Its fields are placed by the form's
//! `GridLayoutManager`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, SharedString, Size, Styled, Window, div, px, size};
use jolt_editor::{Document, Editor};
use jolt_git::{RefKind, Repository};
use jolt_ui::button::Button;
use jolt_ui::checkbox::CheckBox;
use jolt_ui::combo_box::ComboBox;
use jolt_ui::form::BorderedField;
use jolt_ui::grid_layout_manager::{GridConstraints as C, GridLayoutManager, GridPanel, Item, Layout};
use jolt_ui::text_field::{TextField, TextFieldEvent};
use jolt_ui::text_metrics::java_string_width;
use jolt_ui::{ActiveTheme, FontMetrics, Insets};

const ROOT_LABEL: &str = "Git Root:";
const BRANCH_LABEL: &str = "Current Branch:";
const NAME_LABEL: &str = "Tag Name:";
const COMMIT_LABEL: &str = "Commit:";
const MESSAGE_LABEL: &str = "Message:";
const FORCE: &str = "Force";
const VALIDATE: &str = "Validate";
/// The fields' preferred width from the form (`new Dimension(150, -1)`).
const FIELD_PREFERRED_WIDTH: i32 = 150;
/// `myMessageTextArea.setRows(4)`, in a scroll pane whose border keeps 3 around it.
const MESSAGE_ROWS: i32 = 4;
const SCROLL_INSET: f32 = 3.;

/// What the dialog asks to tag.
pub(crate) struct TagRequest {
    pub name: String,
    pub force: bool,
    pub object: String,
    pub message: String,
}

pub(crate) struct TagDialog {
    repository: Repository,
    root: Entity<ComboBox>,
    current_branch: SharedString,
    name: Entity<TextField>,
    force: Rc<std::cell::Cell<bool>>,
    commit: Entity<TextField>,
    message: Entity<Editor>,
    /// `fetchTags`.
    existing: HashSet<String>,
    /// `GitReferenceValidator`: the text validated last and whether it named a revision.
    validated: Rc<RefCell<Option<(String, bool)>>>,
}

impl TagDialog {
    pub fn new(repository: &Repository, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // `setupRootChooser`: the repository's root, and its current branch beside it.
        let root_path: SharedString = repository.root().display().to_string().into();
        let root = cx.new(|cx| {
            // `SimpleListCellRenderer.create`.
            let mut combo = ComboBox::new(vec![root_path], 0, cx);
            combo.set_simple_renderer();
            combo
        });
        let current_branch = repository.current_branch().unwrap_or_else(|| "(no branch)".to_owned()).into();
        let field = |cx: &mut Context<Self>| {
            let field = cx.new(TextField::new);
            cx.subscribe(&field, |_, _, _: &TextFieldEvent, cx| cx.notify()).detach();
            field
        };
        let (name, commit) = (field(cx), field(cx));
        let message = cx.new(|cx| {
            let mut editor = Editor::new(Arc::new(Document::from_text("")), window, cx);
            editor.set_embedded("", cx);
            // `JTextArea`: the text area's font.
            let theme = cx.theme();
            let (font, font_size) = (jolt_ui::fonts::ui_font(&theme.ui_font_family), theme.ui_font_size);
            editor.set_field_font(font, font_size, cx);
            editor.set_line_cursor_width(1., cx);
            editor
        });
        let existing =
            repository.refs().unwrap_or_default().into_iter().filter(|r| r.kind == RefKind::Tag).map(|r| r.name).collect();
        Self {
            repository: repository.clone(),
            root,
            current_branch,
            name,
            force: Rc::default(),
            commit,
            message,
            existing,
            validated: Rc::default(),
        }
    }

    pub fn focus(&self, cx: &App) -> gpui::FocusHandle {
        gpui::Focusable::focus_handle(self.name.read(cx), cx)
    }

    fn name_text(&self, cx: &App) -> String {
        self.name.read(cx).text().to_owned()
    }

    fn commit_text(&self, cx: &App) -> String {
        self.commit.read(cx).text().trim().to_owned()
    }

    /// Whether the name is a tag's already, which enables Force.
    fn exists(&self, cx: &App) -> bool {
        self.existing.contains(&self.name_text(cx))
    }

    /// `validateFields`: the error text and whether Create Tag is enabled.
    pub fn status(&self, cx: &App) -> (Option<SharedString>, bool) {
        if self.exists(cx) && !self.force.get() {
            return (Some("The tag with the same name exists.".into()), false);
        }
        // `GitReferenceValidator.isInvalid`: the text validated last, found not to name a revision.
        let commit = self.commit_text(cx);
        if self.validated.borrow().as_ref().is_some_and(|(text, valid)| !valid && *text == commit) {
            return (Some("The commit or object name is invalid.".into()), false);
        }
        (None, !self.name_text(cx).is_empty())
    }

    /// The tag it asks for (`runAction`).
    pub fn request(&self, cx: &App) -> TagRequest {
        TagRequest {
            name: self.name_text(cx),
            force: self.exists(cx) && self.force.get(),
            object: self.commit_text(cx),
            message: self.message.read(cx).text(),
        }
    }

    fn label_size(text: &str, window: &Window, cx: &App) -> jolt_ui::Size {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let width = f32::from(java_string_width(text, &font, theme.ui_font_size, window)) as i32;
        jolt_ui::Size::new(width, metrics.height)
    }

    /// The form's grid (`GridLayoutManager(6, 2)`, and the commit row's `(1, 2)`), its components
    /// with their sizes.
    fn grid(&self, window: &Window, cx: &App) -> (GridLayoutManager, Vec<Item>) {
        let label = |row: usize, anchor: i32, text: &str| {
            let size = Self::label_size(text, window, cx);
            Item::new(C::new(row, 0, 1, 1, anchor, C::FILL_NONE, C::SIZEPOLICY_FIXED, C::SIZEPOLICY_FIXED), size, size)
        };
        let field_height = jolt_ui::form::FIELD_HEIGHT as i32;
        // `JTextField`: the field's minimum, 49 wide (`TextField.minimumSize` and its insets).
        let field = jolt_ui::Size::new(49, field_height);
        let combo = jolt_ui::Size::new(self.root.read(cx).preferred_width(window, cx) as i32, field_height);
        let branch = Self::label_size(&self.current_branch, window, cx);
        let force = jolt_ui::Size::new(CheckBox::width(FORCE, window, cx) as i32, jolt_ui::checkbox::HEIGHT as i32);
        let validate = jolt_ui::Size::new(Button::width(VALIDATE, window, cx) as i32, jolt_ui::button::HEIGHT as i32);
        let metrics = {
            let theme = cx.theme();
            FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx)
        };
        let scroll_inset = 2 * SCROLL_INSET as i32;
        let message = jolt_ui::Size::new(1 + scroll_inset, MESSAGE_ROWS * metrics.height + scroll_inset);
        let grow = C::SIZEPOLICY_WANT_GROW;
        let both = C::SIZEPOLICY_CAN_SHRINK | C::SIZEPOLICY_CAN_GROW;
        let commit_row = GridPanel {
            layout: GridLayoutManager::with_margin_and_gaps(1, 2, Insets::all(0), -1, -1),
            insets: Insets::all(0),
            items: vec![
                Item::new(
                    C::new(0, 0, 1, 1, C::ANCHOR_WEST, C::FILL_HORIZONTAL, grow, C::SIZEPOLICY_FIXED)
                        .with_preferred_size(jolt_ui::Size::new(FIELD_PREFERRED_WIDTH, -1)),
                    field,
                    field,
                ),
                Item::new(C::new(0, 1, 1, 1, C::ANCHOR_CENTER, C::FILL_HORIZONTAL, both, C::SIZEPOLICY_FIXED), validate, validate),
            ],
        };
        let items = vec![
            label(0, C::ANCHOR_WEST, ROOT_LABEL),
            Item::new(C::new(0, 1, 1, 1, C::ANCHOR_WEST, C::FILL_HORIZONTAL, C::SIZEPOLICY_CAN_GROW, C::SIZEPOLICY_FIXED), combo, combo),
            label(1, C::ANCHOR_WEST, BRANCH_LABEL),
            Item::new(C::new(1, 1, 1, 1, C::ANCHOR_CENTER, C::FILL_HORIZONTAL, grow, C::SIZEPOLICY_FIXED), branch, branch),
            label(2, C::ANCHOR_WEST, NAME_LABEL),
            Item::new(
                C::new(2, 1, 1, 1, C::ANCHOR_WEST, C::FILL_HORIZONTAL, grow, C::SIZEPOLICY_FIXED)
                    .with_preferred_size(jolt_ui::Size::new(FIELD_PREFERRED_WIDTH, -1)),
                field,
                field,
            ),
            label(5, C::ANCHOR_NORTHWEST, MESSAGE_LABEL),
            Item::new(
                C::new(5, 1, 1, 1, C::ANCHOR_CENTER, C::FILL_BOTH, C::SIZEPOLICY_CAN_SHRINK | grow, C::SIZEPOLICY_CAN_SHRINK | grow),
                message,
                message,
            ),
            label(4, C::ANCHOR_WEST, COMMIT_LABEL),
            Item::new(C::new(3, 1, 1, 1, C::ANCHOR_WEST, C::FILL_NONE, both, C::SIZEPOLICY_FIXED), force, force),
            Item::grid(C::new(4, 1, 1, 1, C::ANCHOR_CENTER, C::FILL_BOTH, both, both), commit_row),
        ];
        (GridLayoutManager::with_margin_and_gaps(6, 2, Insets::all(0), -1, -1), items)
    }

    pub fn preferred_size(&self, window: &Window, cx: &App) -> Size<f32> {
        let (layout, items) = self.grid(window, cx);
        let preferred = layout.preferred_size(&items, Insets::all(0));
        size(preferred.width as f32, preferred.height as f32)
    }

    fn layout(&self, window: &Window, cx: &App) -> Layout {
        let (layout, items) = self.grid(window, cx);
        let preferred = layout.preferred_size(&items, Insets::all(0));
        layout.layout(&items, Insets::all(0), preferred)
    }

    /// `GitReferenceValidator`'s button: resolves the commit's text, remembered with the result.
    fn validate_commit(&mut self, cx: &mut Context<Self>) {
        let commit = self.commit_text(cx);
        let valid = self.repository.resolves(&commit);
        *self.validated.borrow_mut() = Some((commit, valid));
        cx.notify();
    }
}

/// An element at a layout's bounds.
fn place(bounds: Option<jolt_ui::grid_layout_manager::Rectangle>, element: impl IntoElement) -> Option<AnyElement> {
    let bounds = bounds?;
    Some(
        div()
            .absolute()
            .left(px(bounds.x as f32))
            .top(px(bounds.y as f32))
            .w(px(bounds.width as f32))
            .h(px(bounds.height as f32))
            .child(element)
            .into_any_element(),
    )
}

impl Render for TagDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.layout(window, cx);
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let foreground = theme.color_or("Label.foreground", 0xD1D3D9);
        let border = theme.color_or("Component.borderColor", 0x40434A);
        // A `JLabel`'s text, centered in its bounds as Swing lays a label out.
        let label = |text: SharedString, bounds: Option<jolt_ui::grid_layout_manager::Rectangle>| {
            let height = bounds.map_or(0, |bounds| bounds.height);
            place(
                bounds,
                div()
                    .relative()
                    .size_full()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(metrics.top_for_baseline(metrics.label_baseline(0, height)))
                            .line_height(metrics.line_height())
                            .whitespace_nowrap()
                            .text_color(foreground)
                            .child(text),
                    ),
            )
        };
        let b = |index: usize| layout.bounds.get(index).copied().flatten();
        let width = |index: usize| b(index).map_or(0., |bounds| bounds.width as f32);
        let exists = self.exists(cx);
        if !exists {
            self.force.set(false);
        }
        let force = {
            let checked = self.force.clone();
            let this = cx.weak_entity();
            CheckBox::new("tag-force", FORCE, self.force.get()).enabled(exists).on_toggle(move |on, _, cx| {
                checked.set(on);
                this.update(cx, |_, cx| cx.notify()).ok();
            })
        };
        // The commit row's own grid: the field, then Validate (enabled while there is text).
        let commit_row = layout.nested.get(10).cloned().flatten();
        let commit_origin = b(10);
        let (commit_field, validate) = match (commit_row, commit_origin) {
            (Some(row), Some(origin)) => {
                let shift = |bounds: Option<jolt_ui::grid_layout_manager::Rectangle>| {
                    bounds.map(|bounds| jolt_ui::grid_layout_manager::Rectangle { x: bounds.x + origin.x, y: bounds.y + origin.y, ..bounds })
                };
                let field_bounds = shift(row.bounds.first().copied().flatten());
                let button_bounds = shift(row.bounds.get(1).copied().flatten());
                let this = cx.weak_entity();
                let button = Button::new("tag-validate", VALIDATE).enabled(!self.commit_text(cx).is_empty()).on_click(move |_, _, cx| {
                    this.update(cx, |dialog, cx| dialog.validate_commit(cx)).ok();
                });
                (
                    place(field_bounds, BorderedField::new(self.commit.clone(), field_bounds.map_or(0., |b| b.width as f32))),
                    place(button_bounds, button),
                )
            }
            _ => (None, None),
        };
        // The message's scroll pane: its border's line 2 in, the text area inside.
        let message = place(
            b(7),
            div()
                .relative()
                .size_full()
                .child(div().absolute().inset(px(2.)).rounded(px(4.)).border_1().border_color(border))
                .child(div().absolute().inset(px(SCROLL_INSET)).child(self.message.clone())),
        );
        div()
            .relative()
            .size_full()
            .children(label(ROOT_LABEL.into(), b(0)))
            .children(place(b(1), self.root.clone()))
            .children(label(BRANCH_LABEL.into(), b(2)))
            .children(label(self.current_branch.clone(), b(3)))
            .children(label(NAME_LABEL.into(), b(4)))
            .children(place(b(5), BorderedField::new(self.name.clone(), width(5))))
            .children(label(MESSAGE_LABEL.into(), b(6)))
            .children(message)
            .children(label(COMMIT_LABEL.into(), b(8)))
            .children(place(b(9), force))
            .children(commit_field)
            .children(validate)
    }
}
