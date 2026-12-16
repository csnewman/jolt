// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/config/GitVcsPanel.kt
// - plugins/git4idea/backend/src/config/GitVcsApplicationSettings.java
// - plugins/git4idea/backend/src/config/GitVcsProjectSettings.java

//! The Version Control > Git page (`GitVcsPanel`): the git executable, then the Commit and Push
//! groups. The staging area option switches the Commit tool window to staging.

use gpui::{
    App, AppContext as _, Context, Entity, Global, IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Window, div, px,
};
use jolt_ui::button::Button;
use jolt_ui::checkbox::CheckBox;
use jolt_ui::form::{BorderedField, field_width};
use jolt_ui::text_field::{TextField, TextFieldEvent};
use serde_json::{Map, Value};

use crate::form::{Cell, Row, SMALL_GAP, layout};
use crate::text::message;

const GIT: &str = "messages.GitBundle";
const VCS: &str = "messages.VcsBundle";

/// The Git options (`GitVcsApplicationSettings` and `GitVcsProjectSettings`), with their
/// defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct GitOptions {
    pub executable: String,
    pub executable_for_project: bool,
    pub exclude_ignored: bool,
    pub staging_area: bool,
    pub warn_crlf: bool,
    pub warn_detached_head: bool,
    pub warn_large_files: bool,
    pub large_files_mb: u32,
    pub warn_bad_file_names: bool,
    pub cherry_pick_suffix: bool,
    pub auto_update_on_push: bool,
    pub push_dialog: bool,
    pub push_dialog_protected_only: bool,
    pub protected_branches: String,
}

impl Default for GitOptions {
    fn default() -> Self {
        Self {
            executable: String::new(),
            executable_for_project: false,
            exclude_ignored: false,
            staging_area: false,
            warn_crlf: true,
            warn_detached_head: true,
            warn_large_files: true,
            large_files_mb: 50,
            warn_bad_file_names: true,
            cherry_pick_suffix: true,
            auto_update_on_push: false,
            push_dialog: true,
            push_dialog_protected_only: false,
            protected_branches: "master;main".into(),
        }
    }
}

impl Global for GitOptions {}

macro_rules! bool_fields {
    ($($field:ident),*) => {
        impl GitOptions {
            pub fn to_json(&self) -> Map<String, Value> {
                let mut map = Map::new();
                $(map.insert(stringify!($field).into(), Value::Bool(self.$field));)*
                map.insert("executable".into(), Value::from(self.executable.clone()));
                map.insert("large_files_mb".into(), Value::from(self.large_files_mb));
                map.insert("protected_branches".into(), Value::from(self.protected_branches.clone()));
                map
            }

            pub fn from_json(map: &Map<String, Value>) -> Self {
                let mut options = Self::default();
                $(if let Some(value) = map.get(stringify!($field)).and_then(Value::as_bool) { options.$field = value; })*
                if let Some(value) = map.get("executable").and_then(Value::as_str) { options.executable = value.to_owned(); }
                if let Some(value) = map.get("large_files_mb").and_then(Value::as_u64) { options.large_files_mb = value as u32; }
                if let Some(value) = map.get("protected_branches").and_then(Value::as_str) { options.protected_branches = value.to_owned(); }
                options
            }
        }
    };
}

bool_fields!(
    executable_for_project, exclude_ignored, staging_area, warn_crlf, warn_detached_head, warn_large_files, warn_bad_file_names,
    cherry_pick_suffix, auto_update_on_push, push_dialog, push_dialog_protected_only
);

/// The git executable found on the `PATH` (`GitExecutableDetector`), for the field's
/// placeholder.
fn detected_git() -> Option<String> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).find(|path| path.is_file()).map(|path| path.display().to_string())
}

pub struct GitPage {
    options: GitOptions,
    executable: Entity<TextField>,
    large_files: Entity<TextField>,
    protected_branches: Entity<TextField>,
    width: f32,
    _subscriptions: Vec<Subscription>,
}

impl GitPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let options = cx.try_global::<GitOptions>().cloned().unwrap_or_default();
        let field = |text: &str, placeholder: Option<String>, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = TextField::new(cx);
                field.set_text(text, cx);
                if let Some(placeholder) = placeholder {
                    field.set_placeholder(placeholder);
                }
                field
            })
        };
        let executable = field(&options.executable, detected_git().map(|path| format!("Auto-detected: {path}")), cx);
        let large_files = field(&options.large_files_mb.to_string(), None, cx);
        let protected_branches = field(&options.protected_branches, None, cx);
        let subscriptions = [&executable, &large_files, &protected_branches]
            .into_iter()
            .map(|field| cx.subscribe(field, |_, _, _: &TextFieldEvent, cx| cx.notify()))
            .collect();
        Self { options, executable, large_files, protected_branches, width: 0., _subscriptions: subscriptions }
    }

    /// The page's options with the fields' text; a size that does not parse keeps the applied one.
    fn current(&self, cx: &App) -> GitOptions {
        let applied = cx.try_global::<GitOptions>().cloned().unwrap_or_default();
        GitOptions {
            executable: self.executable.read(cx).text().trim().to_owned(),
            large_files_mb: self.large_files.read(cx).text().trim().parse().unwrap_or(applied.large_files_mb),
            protected_branches: self.protected_branches.read(cx).text().to_owned(),
            ..self.options.clone()
        }
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub fn is_modified(&self, cx: &App) -> bool {
        self.current(cx) != cx.try_global::<GitOptions>().cloned().unwrap_or_default()
    }

    pub fn apply(&mut self, cx: &mut Context<Self>) {
        let options = self.current(cx);
        self.options = options.clone();
        cx.set_global(options);
        cx.refresh_windows();
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        *self = Self::new(cx);
        cx.notify();
    }

    fn checkbox(&self, id: &'static str, text: SharedString, checked: bool, set: fn(&mut GitOptions, bool), window: &Window, cx: &mut Context<Self>) -> Cell {
        let width = CheckBox::width(&text, window, cx);
        let page = cx.weak_entity();
        let check = CheckBox::new(id, text.clone(), checked).on_toggle(move |checked, _, cx| {
            page.update(cx, |page, cx| {
                set(&mut page.options, checked);
                cx.notify();
            })
            .ok();
        });
        Cell::checkbox(check, width).searchable(text)
    }
}

impl Render for GitPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let o = self.options.clone();
        let executable_width = 410.;
        let test = message(VCS, "executable.test", cx);
        let test_width = Button::width(&test, window, cx);
        let size_width = field_width(5, window, cx);
        let label = message(VCS, "executable.select.label", cx).replace("{0}", "Git");
        let staging_comment = message(GIT, "settings.enable.staging.area.comment", cx);
        let rows = vec![
            Row::labeled(label, vec![
                Cell::field(BorderedField::new(self.executable.clone(), executable_width), executable_width).gap(SMALL_GAP),
                Cell::field(Button::new("git-test", test.clone()), test_width).searchable(test),
            ]),
            Row::labeled("", vec![self.checkbox("git-project-executable", message(VCS, "executable.project.override", cx), o.executable_for_project, |o, v| o.executable_for_project = v, window, cx)]),
            Row::new(vec![self.checkbox("git-exclude-ignored", message(VCS, "ignored.file.ignored.to.excluded.label", cx), o.exclude_ignored, |o, v| o.exclude_ignored = v, window, cx)]),
            Row::group(message(GIT, "settings.commit.group.title", cx)),
            Row::new(vec![self.checkbox("git-staging", message(GIT, "settings.enable.staging.area", cx), o.staging_area, |o, v| o.staging_area = v, window, cx)]).indent(1),
            Row::comment(staging_comment, true).indent(1),
            Row::new(vec![self.checkbox("git-crlf", message(GIT, "settings.crlf", cx), o.warn_crlf, |o, v| o.warn_crlf = v, window, cx)]).indent(1),
            Row::new(vec![self.checkbox("git-detached", message(GIT, "settings.detached.head", cx), o.warn_detached_head, |o, v| o.warn_detached_head = v, window, cx)]).indent(1),
            Row::new(vec![
                self.checkbox("git-large-files", message(GIT, "settings.large.files", cx), o.warn_large_files, |o, v| o.warn_large_files = v, window, cx).gap(SMALL_GAP),
                Cell::field(BorderedField::new(self.large_files.clone(), size_width), size_width).gap(SMALL_GAP),
                Cell::label(message(GIT, "settings.large.files.suffix", cx), window, cx),
            ])
            .indent(1),
            Row::new(vec![self.checkbox("git-bad-names", message(GIT, "settings.bad.file.names", cx), o.warn_bad_file_names, |o, v| o.warn_bad_file_names = v, window, cx)]).indent(1),
            Row::new(vec![self.checkbox("git-cherry-pick", message(GIT, "settings.add.suffix", cx), o.cherry_pick_suffix, |o, v| o.cherry_pick_suffix = v, window, cx)]).indent(1),
            Row::group(message(GIT, "settings.push.group.title", cx)),
            Row::new(vec![self.checkbox("git-auto-update", message(GIT, "settings.auto.update.on.push.rejected", cx), o.auto_update_on_push, |o, v| o.auto_update_on_push = v, window, cx)]).indent(1),
            Row::new(vec![self.checkbox("git-push-dialog", message(GIT, "settings.push.dialog", cx), o.push_dialog, |o, v| o.push_dialog = v, window, cx)]).indent(1),
            Row::new(vec![self.checkbox("git-push-protected", message(GIT, "settings.push.dialog.for.protected.branches", cx), o.push_dialog_protected_only, |o, v| o.push_dialog_protected_only = v, window, cx)]).indent(2),
            Row::labeled(message(GIT, "settings.protected.branched", cx), vec![Cell::field(BorderedField::new(self.protected_branches.clone(), 470.), 470.)]).indent(1),
        ];
        let (form, _, height) = layout(rows, Some(self.width), window, cx);
        div().w(px(self.width)).h(px(height)).child(form)
    }
}

/// The texts the page shows, for the settings search (see `appearance::search_hits`).
pub(crate) fn search_hits(cx: &mut App) -> Vec<SharedString> {
    let mut hits = vec![message(VCS, "executable.select.label", cx).replace("{0}", "Git").into(), message(VCS, "executable.test", cx)];
    for key in ["executable.project.override", "ignored.file.ignored.to.excluded.label"] {
        hits.push(message(VCS, key, cx));
    }
    for key in [
        "settings.commit.group.title",
        "settings.enable.staging.area",
        "settings.crlf",
        "settings.detached.head",
        "settings.large.files",
        "settings.bad.file.names",
        "settings.add.suffix",
        "settings.push.group.title",
        "settings.auto.update.on.push.rejected",
        "settings.push.dialog",
        "settings.push.dialog.for.protected.branches",
        "settings.protected.branched",
    ] {
        hits.push(message(GIT, key, cx));
    }
    hits
}
