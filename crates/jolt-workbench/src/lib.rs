//! The IDE frame: the window of an open project.

mod annotate;
mod branch_actions;
mod branches_popup;
mod changes_comparator;
mod changes_ui;
mod commit_details;
mod commit_view;
mod context_menus;
mod dialogs;
mod editor_area;
mod git_operations;
mod git_options;
mod island;
mod log_graph;
mod log_view;
pub mod main_menu;
mod main_toolbar;
mod merge_dialog;
mod new_branch_dialog;
mod project_view;
mod pull_dialog;
mod push_dialog;
mod push_operation;
mod rebase_dialog;
mod rebase_process;
mod ref_dialog;
mod remotes_dialog;
mod rename_dialog;
mod reset_dialog;
mod rollback_dialog;
mod stage_tree;
mod stash_dialog;
mod status_bar;
mod tag_dialog;
mod tool_window;
mod update_process;
mod update_project;
mod workbench;

use std::path::PathBuf;

use gpui::{App, AppContext as _, Bounds, Task, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, point, px, size};
use jolt_ui::ActiveTheme;
use jolt_ui::current_theme::main_toolbar as toolbar_theme;

pub use commit_view::VcsSettings;
pub use workbench::Workbench;

/// The open projects, by their windows: what actions outside a window (the Settings dialog) need
/// to know of the project they act on, readable while the window itself is being updated.
#[derive(Default)]
pub struct OpenProjects(pub Vec<OpenProject>);

impl gpui::Global for OpenProjects {}

#[derive(Clone)]
pub struct OpenProject {
    pub window: gpui::WindowId,
    pub name: gpui::SharedString,
    pub root: PathBuf,
}

impl OpenProjects {
    /// The project of `window`, or the first one open.
    pub fn find(window: Option<gpui::WindowId>, cx: &App) -> Option<OpenProject> {
        let projects = &cx.try_global::<Self>()?.0;
        projects.iter().find(|project| Some(project.window) == window).or(projects.first()).cloned()
    }
}

/// Registers key bindings. Call once at startup.
pub fn init(cx: &mut App) {
    jolt_ui::tree::bind_keys(cx);
    jolt_ui::table::bind_keys(cx);
}

/// Opens a window for the project at `root`.
pub fn open_project(root: PathBuf, cx: &mut App) -> Task<anyhow::Result<WindowHandle<Workbench>>> {
    let title = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    // Center the traffic lights vertically in the main toolbar.
    let toolbar_height = toolbar_theme::height(cx.theme());
    let traffic_light_y = (toolbar_height - px(14.)) / 2.;
    // A fractional origin makes the window a pixel taller once macOS rounds its frame.
    let mut bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
    bounds.origin = point(bounds.origin.x.round(), bounds.origin.y.round());
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), traffic_light_y)),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(640.), px(400.))),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| cx.new(|cx| Workbench::new(root, window, cx)))
}
