// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/branch/GitNewBranchDialog.kt
// - plugins/git4idea/backend/src/validators/GitBranchValidator.kt
// - platform/platform-api/src/com/intellij/openapi/ui/DialogPanelValidator.kt (validation on apply)

//! The Create New Branch dialog (`GitNewBranchDialog` as `createOrCheckoutNewBranch` opens it):
//! the name in a one-line editor field, cleaned up as it is typed, and whether to check the
//! branch out or overwrite one of that name. The name is checked when Create is pressed, the error
//! then showing on the field until it is fixed.

use std::cell::Cell as StdCell;
use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, IntoElement, ParentElement, Pixels, Point, Render, Size, Styled, Window, canvas, div, px, size};
use jolt_editor::{EditorTextField, Outline};
use jolt_git::ref_name;
use jolt_ui::checkbox::CheckBox;
use jolt_ui::form_layout::{Cell, Padding, Row, SMALL_GAP, layout, layout_dialog};
use jolt_ui::text_metrics::java_string_width;
use jolt_ui::ActiveTheme;
use jolt_ui::validation_popup::ValidationPopup;

const NAME_LABEL: &str = "Branch Name:";
const CHECKOUT: &str = "Checkout branch";
const OVERWRITE: &str = "Overwrite existing branch";
/// `HEAD`, which no branch may be named.
const HEAD: &str = "HEAD";

/// A failed check of the name (`ValidationInfo`), and whether it lets Create go ahead.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Validation {
    pub message: String,
    pub warning: bool,
}

pub(crate) struct NewBranchDialog {
    field: Entity<EditorTextField>,
    checkout: bool,
    overwrite: bool,
    local_branches: Vec<String>,
    remote_branches: Vec<String>,
    /// The local branches' folders (`collectDirectories`): `a` and `a/b` of `a/b/c`.
    local_directories: Vec<String>,
    /// Create was pressed: from then on the name is checked as it changes
    /// (`DialogWrapper.startTrackingValidation`).
    validating: bool,
    /// Where the field is in the window, for the error popup over it.
    field_origin: Rc<StdCell<Point<Pixels>>>,
    /// The popup's message while one shows (or is opening), and its window.
    popup_shown: Option<(String, bool)>,
    popup_window: Option<gpui::WindowHandle<ValidationPopup>>,
}

/// Branch names compare as the file system compares file names (`GitReference.BRANCH_NAME_HASHING_STRATEGY`):
/// ignoring case on macOS and Windows.
pub(crate) fn same_branch(a: &str, b: &str) -> bool {
    if cfg!(any(target_os = "macos", target_os = "windows")) { a.eq_ignore_ascii_case(b) } else { a == b }
}

impl NewBranchDialog {
    pub fn new(initial_name: &str, refs: &[jolt_git::Ref], window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| EditorTextField::new(initial_name, window, cx));
        // The name starts selected (`selectAll`).
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.select_all(cx));
        // `cleanBranchNameAndAdjustCursorIfNeeded`, after each change.
        cx.observe(&editor, |this, editor, cx| {
            let text = editor.read(cx).text();
            let fixed = ref_name::clean_up_on_typing(&text);
            if fixed != text {
                let caret = editor.read(cx).caret_offset();
                let before: String = text.chars().take(caret).collect();
                let caret = ref_name::clean_up_on_typing(&before).chars().count();
                cx.defer(move |cx| editor.update(cx, |editor, cx| editor.set_text(&fixed, caret, cx)));
            }
            cx.notify();
            let _ = this;
        })
        .detach();
        // The popup goes with the dialog.
        cx.on_release(|this, cx| {
            if let Some(popup) = this.popup_window.take() {
                popup.update(cx, |_, window, _| window.remove_window()).ok();
            }
        })
        .detach();
        let names = |kind: jolt_git::RefKind| refs.iter().filter(|r| r.kind == kind).map(|r| r.name.clone()).collect::<Vec<_>>();
        let local_branches = names(jolt_git::RefKind::LocalBranch);
        let mut local_directories: Vec<String> = Vec::new();
        for branch in &local_branches {
            let mut end = 0;
            while let Some(slash) = branch[end..].find('/') {
                let directory = branch[..end + slash].to_owned();
                if !local_directories.contains(&directory) {
                    local_directories.push(directory);
                }
                end += slash + 1;
            }
        }
        Self {
            field,
            checkout: true,
            overwrite: false,
            local_branches,
            remote_branches: names(jolt_git::RefKind::RemoteBranch),
            local_directories,
            validating: false,
            field_origin: Rc::default(),
            popup_shown: None,
            popup_window: None,
        }
    }

    /// The name as Create takes it (`cleanUpBranchName`, trimmed).
    pub fn name(&self, cx: &App) -> String {
        ref_name::clean_up(&self.field.read(cx).text(cx)).trim().to_owned()
    }

    pub fn checkout(&self) -> bool {
        self.checkout
    }

    pub fn overwrite(&self) -> bool {
        self.overwrite
    }

    pub fn focus(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }

    fn conflicting_local(&self, name: &str) -> bool {
        self.local_branches.iter().any(|branch| same_branch(branch, name))
    }

    /// `validateBranchName(onApply = true)`.
    fn check(&self, cx: &App) -> Option<Validation> {
        let name = self.name(cx);
        let error = |message: String| Some(Validation { message, warning: false });
        // `checkRefNameEmptyOrHead`, `conflictsWithRemoteBranch`, `conflictsWithLocalBranchDirectory`.
        if name.trim().is_empty() {
            return error("Specify name for the new branch".into());
        }
        if name.eq_ignore_ascii_case(HEAD) {
            return error("HEAD is a reserved keyword".into());
        }
        if self.remote_branches.iter().any(|branch| same_branch(branch, &name)) {
            return error(format!("Branch name {name} conflicts with remote branch with the same name"));
        }
        if self.local_directories.contains(&name) {
            return error(format!("Branch name {name} conflicts with local branch directory with the same name"));
        }
        // `conflictsWithLocalBranch`: unless overwritten, with the reset option's advice.
        if self.conflicting_local(&name) && !self.overwrite {
            return error(format!("Branch name {name} already exists.<br>Change the name or overwrite existing branch"));
        }
        None
    }

    /// The validation shown: none until Create was pressed.
    pub fn validation(&self, cx: &App) -> Option<Validation> {
        if self.validating { self.check(cx) } else { None }
    }

    /// Create was pressed (`doOKAction` with `doValidateAll`): whether the dialog may close.
    pub fn apply(&mut self, cx: &mut Context<Self>) -> bool {
        self.validating = true;
        cx.notify();
        self.check(cx).is_none_or(|validation| validation.warning)
    }

    fn label_width(window: &Window, cx: &App) -> f32 {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        f32::from(java_string_width(NAME_LABEL, &font, theme.ui_font_size, window))
    }

    fn rows(&self, field_width: f32, window: &Window, cx: &mut Context<Self>) -> Vec<Row> {
        let field_height = EditorTextField::height(cx);
        let baseline = EditorTextField::baseline(cx);
        let padding = jolt_editor::text_field::VISUAL_PADDING;
        let origin = self.field_origin.clone();
        let field = div()
            .relative()
            .w(px(field_width))
            .h(px(field_height))
            .child(self.field.clone())
            .child(canvas(move |bounds, _, _| origin.set(bounds.origin), |_, _, _, _| {}).absolute().top_0().left_0().size_full());
        let field_cell = Cell::new(field, field_width, field_height, Padding::all(padding), Some(baseline));
        let this = cx.weak_entity();
        let checkout = CheckBox::new("new-branch-checkout", CHECKOUT, self.checkout).on_toggle({
            let this = this.clone();
            move |checked, _, cx| {
                this.update(cx, |this, cx| {
                    this.checkout = checked;
                    cx.notify();
                })
                .ok();
            }
        });
        // `HasConflictingLocalBranchPredicate`: overwriting needs a branch to overwrite.
        let conflict = self.conflicting_local(&self.name(cx));
        let overwrite = CheckBox::new("new-branch-overwrite", OVERWRITE, self.overwrite).enabled(conflict).on_toggle(move |checked, _, cx| {
            this.update(cx, |this, cx| {
                this.overwrite = checked;
                cx.notify();
            })
            .ok();
        });
        vec![
            Row::labeled(NAME_LABEL, vec![field_cell]),
            // `row("")`: under the field, the label's column empty.
            Row::labeled("", vec![
                Cell::checkbox(checkout, CheckBox::width(CHECKOUT, window, cx)),
                Cell::checkbox(overwrite, CheckBox::width(OVERWRITE, window, cx)),
            ]),
        ]
    }

    /// The field's width: filling its row to the panel's edge, as wide as the other rows make the
    /// panel, its focus room on both sides.
    fn field_width(&self, window: &Window, cx: &mut Context<Self>) -> f32 {
        let (_, visual_width, _) = layout(self.rows(0., window, cx), None, window, cx);
        let padding = jolt_editor::text_field::VISUAL_PADDING;
        visual_width - Self::label_width(window, cx) - SMALL_GAP + 2. * padding
    }

    /// The panel's preferred size, the field's focus room past its right edge included.
    pub fn preferred_size(&self, window: &Window, cx: &mut Context<Self>) -> Size<f32> {
        let field_width = self.field_width(window, cx);
        let (_, width, height) = layout_dialog(self.rows(field_width, window, cx), window, cx);
        size(width, height)
    }
}

impl Render for NewBranchDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let validation = self.validation(cx);
        let outline = validation.as_ref().map(|validation| if validation.warning { Outline::Warning } else { Outline::Error });
        self.field.update(cx, |field, cx| field.set_outline(outline, cx));
        let field_width = self.field_width(window, cx);
        let (form, _, _) = layout_dialog(self.rows(field_width, window, cx), window, cx);
        // `ComponentValidator`: the popup shows while the field has the focus.
        let focused = self.field.focus_handle(cx).contains_focused(window, cx);
        let wanted = validation.filter(|_| focused).map(|validation| (validation.message, validation.warning));
        if wanted != self.popup_shown {
            self.popup_shown = wanted.clone();
            let old = self.popup_window.take();
            let origin = self.field_origin.get();
            let parent = window.window_handle();
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                if let Some(old) = old {
                    old.update(cx, |_, window, _| window.remove_window()).ok();
                }
                let Some((message, warning)) = wanted.clone() else { return };
                let Ok(task) = cx.update_window(parent, |_, window, cx| ValidationPopup::open(&message, warning, origin, 0., window, cx)) else {
                    return;
                };
                cx.spawn(async move |cx| {
                    let Ok(popup) = task.await else { return };
                    cx.update(|cx| {
                        // A popup another change has outdated while it opened closes again.
                        let current = this.update(cx, |this, _| {
                            let current = this.popup_shown == wanted;
                            if current {
                                this.popup_window = Some(popup);
                            }
                            current
                        });
                        if !current.unwrap_or(false) {
                            popup.update(cx, |_, window, _| window.remove_window()).ok();
                        }
                    });
                })
                .detach();
            });
        }
        div().size_full().child(form)
    }
}
