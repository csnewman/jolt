//! Jolt: opens the project given on the command line, or the current directory.

mod menus;

use std::path::PathBuf;

use gpui::{App, TaskExt as _};
use gpui_platform::application;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().expect("no current directory"));
    let root = root.canonicalize().unwrap_or(root);

    application().run(move |cx: &mut App| {
        let theme = std::env::var("JOLT_THEME").unwrap_or_else(|_| jolt_theme::default_theme_id(true).to_owned());
        if let Err(error) = jolt_ui::init(&theme, cx) {
            log::error!("cannot load theme {theme:?}: {error}");
            jolt_ui::init(jolt_theme::default_theme_id(true), cx).expect("the default theme loads");
        }
        jolt_workbench::init(cx);
        menus::init(cx);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        jolt_workbench::open_project(root.clone(), cx).detach_and_log_err(cx);
        cx.activate(true);
    });
}
