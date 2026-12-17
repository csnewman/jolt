// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/pull/GitPullDialog.kt
// - plugins/git4idea/backend/src/pull/GitPullOption.kt
// - plugins/git4idea/backend/src/pull/GitPullSettings.java
// - plugins/git4idea/backend/src/merge/GitMergeDialog.kt (createSouthPanelWithOptionsDropDown)
// - plugins/git4idea/backend/src/merge/dialog/CmdLabel.kt
// - plugins/git4idea/backend/src/merge/dialog/GitOptionsPanel.kt
// - plugins/git4idea/backend/src/merge/dialog/OptionButton.kt
// - plugins/git4idea/backend/src/merge/dialog/GitOptionsPopupBuilder.kt
// - plugins/git4idea/backend/src/merge/dialog/OptionListCellRenderer.kt
// - platform/platform-api/src/com/intellij/ui/components/TagButton.java

//! The Pull dialog (`GitPullDialog`) for the project's one repository: "git pull", the remote and
//! the branch to pull, joined into one field; the options chosen from "Modify options" as tags
//! under it; Pull checks that the branch exists.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement, Pixels, Point, Render,
    SharedString, Size, StatefulInteractiveElement as _, Styled, Window, WindowHandle, canvas, div, px, size,
};
use jolt_git::{RefKind, Repository};
use jolt_ui::combo_box::{ComboBox, ComboBoxEvent, Flat};
use jolt_ui::list_popup::{ColoredRenderer, ListEntry, ListItem, ListPopup, ListPopupEvent, ListStyle};
use jolt_ui::text_metrics::java_string_width;
use jolt_ui::validation_popup::ValidationTooltip;
use jolt_ui::{ActiveTheme, FontMetrics};

/// `CmdLabel`'s width (`JBDimension(85, …)`) and the label's gap before its text.
const CMD_WIDTH: f32 = 85.;
const CMD_TEXT_X: f32 = 6.;
/// The branch field's least width (`minWidth("250")`), which takes the rest of the row.
const BRANCH_MIN_WIDTH: f32 = 250.;
/// The remote field's least width (`minWidth("90")`).
const REMOTE_MIN_WIDTH: f32 = 90.;
/// MigLayout's default gap on macOS, between the rows and between the tags (`PlatformDefaults`).
const GAP: f32 = 7.;
/// `TagButton`: its close button 16 wide, 9 from the right, a pixel below center; the text
/// centered in the room `margin.right` (16) leaves.
const TAG_CLOSE_SIZE: f32 = 16.;
const TAG_CLOSE_RIGHT: f32 = 9.;
const TAG_MARGIN_RIGHT: f32 = 16.;
/// `createSouthPanelWithOptionsDropDown`: the left panel's gap (`hgap = 5`) on both sides of its
/// empty center, between the help button and the link.
const LINK_GAP: f32 = 2. * 5.;
/// `DropDownLink`: its icon a pixel after the text, and its focus insets (0, 1).
const LINK_ICON_GAP: f32 = 1.;
const LINK_FOCUS_INSET: f32 = 1.;
/// The popup below the link (`DropDownLink.showPopup`: at its height and 4 more).
const LINK_POPUP_GAP: f32 = 4.;
/// `OptionListCellRenderer`: the options' column 50 past the longest description.
const OPTION_COLUMN_GAP: f32 = 50.;
/// Where the chosen options are kept (`GitPullSettings.OPTIONS`).
const OPTIONS_KEY: &str = "Git.Pull.Settings.OPTIONS";

/// `GitPullOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PullOption {
    Rebase,
    FfOnly,
    NoFf,
    Squash,
    NoCommit,
    NoVerify,
}

impl PullOption {
    const ALL: [Self; 6] = [Self::Rebase, Self::FfOnly, Self::NoFf, Self::Squash, Self::NoCommit, Self::NoVerify];

    pub(crate) fn flag(self) -> &'static str {
        match self {
            Self::Rebase => "--rebase",
            Self::FfOnly => "--ff-only",
            Self::NoFf => "--no-ff",
            Self::Squash => "--squash",
            Self::NoCommit => "--no-commit",
            Self::NoVerify => "--no-verify",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Rebase => "Rebase the current branch on top of incoming changes",
            Self::FfOnly => "Merge only if it can be fast-forwarded",
            Self::NoFf => "Create a merge commit even if it can be fast-forwarded",
            Self::Squash => "Create a single commit for all pulled changes",
            Self::NoCommit => "Merge, but do not commit the result",
            Self::NoVerify => "Bypass the pre-merge and commit message hooks",
        }
    }

    /// `isOptionSuitable`: whether `other` goes with this option.
    fn allows(self, other: Self) -> bool {
        use PullOption::*;
        match self {
            Rebase => !matches!(other, FfOnly | NoFf | Squash | NoCommit),
            FfOnly => !matches!(other, NoFf | Squash | Rebase),
            NoFf => !matches!(other, FfOnly | Squash | Rebase),
            Squash => !matches!(other, NoFf | FfOnly | Rebase),
            NoCommit => other != Rebase,
            NoVerify => true,
        }
    }
}

/// What the dialog asks to pull.
pub(crate) struct PullRequest {
    pub remote: String,
    pub branch: String,
    pub options: Vec<PullOption>,
}

pub(crate) struct PullDialog {
    root: std::path::PathBuf,
    /// The remotes' branches, without the remote's name, in natural order.
    branches: Vec<(String, Vec<String>)>,
    remote: Entity<ComboBox>,
    branch: Entity<ComboBox>,
    options: Vec<PullOption>,
    popup: Option<WindowHandle<ListPopup>>,
    /// Pull was pressed: the branch is checked as it changes (`startTrackingValidation`).
    validating: bool,
    branch_origin: Rc<Cell<Point<Pixels>>>,
    link_bounds: Rc<Cell<gpui::Bounds<Pixels>>>,
    tooltip: ValidationTooltip,
}

impl PullDialog {
    pub fn new(repository: &Repository, root: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let refs = repository.refs().unwrap_or_default();
        let remotes = repository.remotes().unwrap_or_default();
        let current = repository.current_branch();
        let tracked = current.as_ref().and_then(|current| {
            refs.iter().find(|r| r.kind == RefKind::LocalBranch && r.name == *current).and_then(|r| r.upstream.clone())
        });
        let branches: Vec<(String, Vec<String>)> = remotes
            .iter()
            .map(|remote| {
                let prefix = format!("{remote}/");
                let mut names: Vec<String> = refs
                    .iter()
                    .filter(|r| r.kind == RefKind::RemoteBranch)
                    .filter_map(|r| r.name.strip_prefix(&prefix).map(str::to_owned))
                    .collect();
                names.sort_by(|a, b| jolt_ui::strings::natural_compare(a, b));
                (remote.clone(), names)
            })
            .collect();
        // `getDefaultOrFirstRemote` after the tracked remote.
        let selected_remote = tracked
            .as_ref()
            .and_then(|(remote, _)| remotes.iter().position(|r| r == remote))
            .or_else(|| remotes.iter().position(|r| r == "origin"))
            .unwrap_or(0);
        // `updateBranchesField`: the tracked branch, else the remote's branch of the current
        // branch's name, else nothing.
        let remote_name = remotes.get(selected_remote).cloned().unwrap_or_default();
        let names = branches.get(selected_remote).map(|(_, names)| names.clone()).unwrap_or_default();
        let preselected = tracked
            .as_ref()
            .filter(|(remote, _)| *remote == remote_name)
            .map(|(remote, upstream)| upstream.strip_prefix(&format!("{remote}/")).unwrap_or(upstream).to_owned())
            .or_else(|| current.clone().filter(|current| names.contains(current)))
            .unwrap_or_default();
        let remote = cx.new(|cx| {
            let mut combo = ComboBox::new(remotes.iter().map(|r| SharedString::from(r.clone())).collect(), selected_remote, cx);
            combo.set_simple_renderer();
            combo.set_flat(Flat { outer: (2., 0., 2., 0.), left: true, right: true });
            combo
        });
        let remote_width = remote.read(cx).preferred_width(window, cx).max(REMOTE_MIN_WIDTH);
        remote.update(cx, |combo, _| combo.set_width(remote_width));
        let branch = cx.new(|cx| {
            let mut combo = ComboBox::editable(names.iter().map(|n| SharedString::from(n.clone())).collect(), &preselected, cx);
            combo.set_flat(Flat { outer: (2., 0., 2., 2.), left: false, right: true });
            if let Some(editor) = combo.editor() {
                editor.update(cx, |field, _| field.set_placeholder("Specify branch"));
            }
            combo
        });
        cx.subscribe(&remote, |this, _, event: &ComboBoxEvent, cx| {
            let ComboBoxEvent::Changed(index) = event;
            this.remote_changed(*index, cx);
        })
        .detach();
        cx.observe(&branch, |_, _, cx| cx.notify()).detach();
        if let Some(editor) = branch.read(cx).editor().cloned() {
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        }
        cx.on_release(|this: &mut Self, cx| {
            this.tooltip.close(cx);
            if let Some(popup) = this.popup.take() {
                popup.update(cx, |_, window, _| window.remove_window()).ok();
            }
        })
        .detach();
        // `GitPullSettings`: the options chosen last time.
        let options = jolt_settings::ProjectProperties::get(&root, OPTIONS_KEY)
            .and_then(|value| value.as_array().cloned())
            .map(|flags| {
                flags.iter().filter_map(|flag| flag.as_str()).filter_map(|flag| PullOption::ALL.into_iter().find(|o| o.flag() == flag)).collect()
            })
            .unwrap_or_default();
        Self {
            root,
            branches,
            remote,
            branch,
            options,
            popup: None,
            validating: preselected.is_empty(),
            branch_origin: Rc::default(),
            link_bounds: Rc::default(),
            tooltip: ValidationTooltip::default(),
        }
    }

    fn remote_changed(&mut self, index: usize, cx: &mut Context<Self>) {
        let names = self.branches.get(index).map(|(_, names)| names.clone()).unwrap_or_default();
        let previous = self.branch.read(cx).selected_text(cx).to_string();
        let keep = if names.contains(&previous) { previous } else { String::new() };
        self.branch.update(cx, |combo, cx| {
            combo.set_items(names.iter().map(|n| SharedString::from(n.clone())).collect(), 0, cx);
            if let Some(editor) = combo.editor().cloned() {
                editor.update(cx, |field, cx| field.set_text(&keep, cx));
            }
        });
        cx.notify();
    }

    /// The branch focused first (`getPreferredFocusedComponent`).
    pub fn focus(&self, cx: &App) -> gpui::FocusHandle {
        use gpui::Focusable as _;
        self.branch.focus_handle(cx)
    }

    fn remote_width(&self, window: &Window, cx: &App) -> f32 {
        self.remote.read(cx).preferred_width(window, cx)
    }

    /// The command row, and the tags' row under it while options are chosen.
    pub fn preferred_size(&self, window: &Window, cx: &App) -> Size<f32> {
        size(CMD_WIDTH + self.remote_width(window, cx) + BRANCH_MIN_WIDTH, self.preferred_height(cx))
    }

    pub fn preferred_height(&self, cx: &App) -> f32 {
        let row = Flat { outer: (2., 0., 2., 0.), left: true, right: true }.height();
        let _ = cx;
        if self.options.is_empty() { row } else { row + GAP + jolt_ui::button::HEIGHT }
    }

    /// The remote's name, as the title and the pull take it.
    pub fn remote_name(&self, cx: &App) -> String {
        self.remote.read(cx).selected_text(cx).to_string()
    }

    /// `doValidateAll`: the branch must be one of the remote's.
    fn validation(&self, cx: &App) -> Option<String> {
        let text = self.branch.read(cx).selected_text(cx).to_string();
        if text.is_empty() {
            return Some("The branch to pull from should be selected.".to_owned());
        }
        // `GitBranchUtil.equalBranches`: ignoring case where the file system does.
        let matches = |item: &SharedString| if cfg!(target_os = "linux") { item.as_ref() == text } else { item.eq_ignore_ascii_case(&text) };
        if !self.branch.read(cx).items().iter().any(matches) {
            return Some("There is no matching branch.".to_owned());
        }
        None
    }

    /// Pull pressed: valid, or the branch's error shown from now on.
    pub fn try_accept(&mut self, cx: &mut Context<Self>) -> bool {
        self.validating = true;
        cx.notify();
        self.validation(cx).is_none()
    }

    /// The pull it asks for, with the options saved for next time (`GitPullSettings`).
    pub fn request(&self, cx: &App) -> PullRequest {
        let flags: Vec<serde_json::Value> = self.options.iter().map(|option| option.flag().into()).collect();
        jolt_settings::ProjectProperties::set(&self.root, OPTIONS_KEY, flags.into());
        let branch = self.branch.read(cx).selected_text(cx).to_string();
        // The item the text names.
        let branch = self.branch.read(cx).items().iter().find(|item| item.eq_ignore_ascii_case(&branch)).map(|item| item.to_string()).unwrap_or(branch);
        PullRequest { remote: self.remote_name(cx), branch, options: self.options.clone() }
    }

    /// `optionChosen`: chosen options toggle; one the chosen ones don't allow can't be chosen.
    fn toggle(&mut self, option: PullOption, cx: &mut Context<Self>) {
        if let Some(index) = self.options.iter().position(|chosen| *chosen == option) {
            self.options.remove(index);
        } else if self.options.iter().all(|chosen| chosen.allows(option)) {
            self.options.push(option);
        } else {
            return;
        }
        if let Some(popup) = self.popup {
            let entries = self.option_entries();
            popup.update(cx, |popup, _, cx| popup.set_entries(entries, cx)).ok();
        }
        cx.notify();
    }

    /// `GitOptionsPopupBuilder`'s rows: a check mark on the chosen ones, each option's
    /// description and its flag.
    fn option_entries(&self) -> Vec<ListEntry> {
        PullOption::ALL
            .into_iter()
            .map(|option| {
                let chosen = self.options.contains(&option);
                let enabled = chosen || self.options.iter().all(|other| other.allows(option));
                let mut item = ListItem::new(option.flag(), option.description()).enabled(enabled).column(option.flag());
                if chosen {
                    item = item.icon("darcula/checkmark.svg");
                }
                ListEntry::Item(item)
            })
            .collect()
    }

    /// "Modify options" (`DropDownLink`): the options' popup in a window of its own, under the link.
    fn show_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.is_some() {
            return;
        }
        let bounds = self.link_bounds.get();
        let style = ListStyle {
            colored_renderer: Some(ColoredRenderer { icon_gap: jolt_ui::colored_text::ICON_TEXT_GAP, column_gap: OPTION_COLUMN_GAP }),
            keep_open: true,
            own_window: true,
            ..Default::default()
        };
        let entries = self.option_entries();
        let popup = cx.new(|cx| ListPopup::new(Some("Add Pull Options".into()), entries, Point::default(), cx).with_style(style));
        let popup_size = popup.read(cx).size_for_window(window, cx);
        let origin = window.bounds().origin + gpui::point(bounds.origin.x, bounds.origin.y + bounds.size.height + px(LINK_POPUP_GAP));
        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(origin, size(px(popup_size.width), px(popup_size.height))))),
            titlebar: None,
            focus: true,
            kind: gpui::WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: gpui::WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };
        let this = cx.weak_entity();
        cx.subscribe(&popup, move |this, _, event: &ListPopupEvent, cx| match event {
            ListPopupEvent::Chosen(flag) => {
                if let Some(option) = PullOption::ALL.into_iter().find(|option| option.flag() == flag.as_ref()) {
                    this.toggle(option, cx);
                }
            }
            ListPopupEvent::Dismissed => this.close_options(cx),
        })
        .detach();
        let root = popup.clone();
        let task = cx.open_window(options, move |window, cx| {
            // The popup closes when another window takes the focus (`cancelOnWindowDeactivation`).
            let owner = this.clone();
            root.update(cx, |_, cx| {
                cx.observe_window_activation(window, move |_, window, cx| {
                    if !window.is_window_active() {
                        owner.update(cx, |this, cx| this.close_options(cx)).ok();
                    }
                })
                .detach();
            });
            let focus = {
                use gpui::Focusable as _;
                root.focus_handle(cx)
            };
            window.focus(&focus, cx);
            root
        });
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let Ok(handle) = task.await else { return };
            this.update(cx, |this, _| this.popup = Some(handle)).ok();
        })
        .detach();
        let _ = window;
    }

    fn close_options(&mut self, cx: &mut Context<Self>) {
        if let Some(popup) = self.popup.take() {
            cx.defer(move |cx| {
                popup.update(cx, |_, window, _| window.remove_window()).ok();
            });
        }
        cx.notify();
    }

    /// The south panel's link (`createSouthPanelWithOptionsDropDown`): "Modify options" and its
    /// chevron, after the help button and the left panel's gaps.
    pub fn link_width(window: &Window, cx: &App) -> f32 {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        LINK_GAP + LINK_FOCUS_INSET + f32::from(java_string_width("Modify options", &font, theme.ui_font_size, window)) + LINK_ICON_GAP + 16. + LINK_FOCUS_INSET
    }

    pub fn render_link(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let text_width = f32::from(java_string_width("Modify options", &font, theme.ui_font_size, window));
        let height = jolt_ui::button::HEIGHT;
        let link = theme.color_or("Link.activeForeground", 0x71A1FE);
        let measured = self.link_bounds.clone();
        let this = cx.weak_entity();
        div().flex_none().pl(px(LINK_GAP)).child(
            div()
                .id("pull-modify-options")
                .relative()
                .w(px(LINK_FOCUS_INSET + text_width + LINK_ICON_GAP + 16. + LINK_FOCUS_INSET))
                .h(px(height))
                .cursor_pointer()
                .child(canvas(move |bounds, _, _| measured.set(bounds), |_, _, _, _| {}).absolute().size_full())
                .child(
                    div()
                        .absolute()
                        .left(px(LINK_FOCUS_INSET))
                        .top(metrics.top_for_baseline(metrics.label_baseline(0, height as i32)))
                        .line_height(metrics.line_height())
                        .whitespace_nowrap()
                        .text_color(link)
                        .child("Modify options"),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(LINK_FOCUS_INSET + text_width + LINK_ICON_GAP))
                        .top(px(((height - 16.) / 2.).floor()))
                        .child(jolt_ui::icon("expui/general/chevronDown.svg")),
                )
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    this.update(cx, |this, cx| this.show_options(window, cx)).ok();
                }),
        )
        .into_any_element()
    }

    /// `CmdLabel`: "git pull" in a frame open to the right (an even-odd ring of the field's
    /// outline), the label 6 in and centered.
    fn render_command(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let border = theme.color_or("Component.borderColor", 0x40434A);
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let height = Flat { outer: (2., 0., 2., 0.), left: true, right: true }.height();
        let label_height = metrics.height;
        let label_top = (height as i32 - label_height) / 2;
        div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(CMD_WIDTH))
            .h(px(height))
            .child(div().absolute().left_0().top(px(2.)).w(px(1.)).h(px(height - 4.)).bg(border))
            .child(div().absolute().left_0().top(px(2.)).w(px(CMD_WIDTH)).h(px(1.)).bg(border))
            .child(div().absolute().left_0().top(px(height - 3.)).w(px(CMD_WIDTH)).h(px(1.)).bg(border))
            .child(
                div()
                    .absolute()
                    .left(px(CMD_TEXT_X))
                    .top(metrics.top_for_baseline(metrics.label_baseline(label_top, label_height)))
                    .line_height(metrics.line_height())
                    .whitespace_nowrap()
                    .text_color(theme.color_or("Label.foreground", 0xD1D3D9))
                    .child("git pull"),
            )
            .into_any_element()
    }

    /// `GitOptionsPanel`: a `TagButton` for each chosen option, in a line.
    fn render_tags(&self, top: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
        let fill = theme.color_or("Tag.background", 0x26282C);
        let foreground = theme.color_or("Button.foreground", 0xD1D3D9);
        let height = jolt_ui::button::HEIGHT;
        let insets = jolt_ui::button::INSETS;
        let mut x = 0.;
        let mut tags = div().absolute().left_0().top(px(top)).h(px(height)).w_full();
        for option in self.options.clone() {
            let text = option.flag();
            let text_width = f32::from(java_string_width(text, &font, theme.ui_font_size, window));
            // `TagButton`: a button's width with `margin.right`'s room for the close button.
            let width = (28. + text_width + 2. * insets).max(78.) + TAG_MARGIN_RIGHT - 2. * insets;
            let text_x = insets + (((width - 2. * insets - TAG_MARGIN_RIGHT) - text_width) / 2.).floor();
            let this = cx.weak_entity();
            tags = tags.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top_0()
                    .w(px(width))
                    .h(px(height))
                    // A pill: its arc the body's height.
                    .child(div().absolute().left(px(insets)).top(px(insets)).w(px(width - 2. * insets)).h(px(height - 2. * insets)).rounded(px((height - 2. * insets) / 2.)).bg(fill))
                    .child(
                        div()
                            .absolute()
                            .left(px(text_x))
                            .top(metrics.top_for_baseline(metrics.label_baseline(insets as i32, (height - 2. * insets) as i32)))
                            .line_height(metrics.line_height())
                            .whitespace_nowrap()
                            .text_color(foreground)
                            .child(text),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("pull-tag-close-{text}")))
                            .absolute()
                            .left(px(width - TAG_CLOSE_SIZE - TAG_CLOSE_RIGHT))
                            .top(px(((height - TAG_CLOSE_SIZE) / 2.).floor() + 1.))
                            .child(jolt_ui::icon("expui/general/closeSmall.svg"))
                            .on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| this.toggle(option, cx)).ok();
                            }),
                    ),
            );
            x += width + GAP;
        }
        tags.into_any_element()
    }
}

impl Render for PullDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let remote_width = self.remote_width(window, cx);
        let error = self.validating.then(|| self.validation(cx)).flatten();
        self.branch.update(cx, |combo, cx| combo.set_error(error.is_some(), cx));
        // `ComponentValidator`: the error's popup while the branch has the focus.
        let focused = {
            use gpui::Focusable as _;
            self.branch.focus_handle(cx).contains_focused(window, cx)
        };
        self.tooltip.show(error.filter(|_| focused).map(|error| (error, false)), self.branch_origin.get(), 2., window, cx);
        let row_height = Flat { outer: (2., 0., 2., 0.), left: true, right: true }.height();
        let origin = self.branch_origin.clone();
        let tags = (!self.options.is_empty()).then(|| self.render_tags(row_height + GAP, window, cx));
        div()
            .size_full()
            .relative()
            .child(self.render_command(cx))
            .child(div().absolute().left(px(CMD_WIDTH)).top_0().child(self.remote.clone()))
            .child(
                div()
                    .absolute()
                    .left(px(CMD_WIDTH + remote_width))
                    .right_0()
                    .top_0()
                    .child(canvas(move |bounds, _, _| origin.set(bounds.origin), |_, _, _, _| {}).absolute().size_full())
                    .child(self.branch.clone()),
            )
            .children(tags)
    }
}

/// The branch field fills the row's rest (`growX`).
pub(crate) fn fill_branch(dialog: &Entity<PullDialog>, width: f32, window: &Window, cx: &mut App) {
    let remote_width = dialog.read(cx).remote_width(window, cx);
    let branch = dialog.read(cx).branch.clone();
    branch.update(cx, |combo, _| combo.set_width((width - CMD_WIDTH - remote_width).max(BRANCH_MIN_WIDTH)));
}
