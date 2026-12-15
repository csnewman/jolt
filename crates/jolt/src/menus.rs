//! The macOS menu bar. Until the action system is ported, it lists IntelliJ's top-level menus
//! with a few working items; the rest arrive with the actions from IntelliJ's action XML.

use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions};
use jolt_theme::{ISLANDS_DARK_ID, ISLANDS_LIGHT_ID};
use jolt_ui::{ActiveTheme, Theme};

actions!(jolt, [Quit, Hide, HideOthers, ShowAll, UseIslandsDark, UseIslandsLight, NotYetPorted]);

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &UseIslandsDark, cx| set_theme(ISLANDS_DARK_ID, cx));
    cx.on_action(|_: &UseIslandsLight, cx| set_theme(ISLANDS_LIGHT_ID, cx));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]);
    set_menus(cx);
}

fn set_theme(id: &str, cx: &mut App) {
    match Theme::set(id, cx) {
        Ok(()) => set_menus(cx),
        Err(error) => log::error!("cannot load theme {id:?}: {error}"),
    }
}

/// A placeholder item for an action that is not ported yet.
fn todo(name: &str) -> MenuItem {
    MenuItem::action(name.to_owned(), NotYetPorted).disabled(true)
}

fn set_menus(cx: &mut App) {
    let theme = cx.theme().id().to_owned();
    cx.set_menus([
        Menu::new("Jolt").items([
            todo("About Jolt"),
            MenuItem::separator(),
            todo("Settings…"),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Jolt", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Jolt", Quit),
        ]),
        Menu::new("File").items([
            todo("New"),
            todo("Open…"),
            todo("Recent Projects"),
            todo("Close Project"),
            MenuItem::separator(),
            todo("Settings…"),
            todo("Project Structure…"),
            MenuItem::separator(),
            todo("Save All"),
            todo("Reload All from Disk"),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", NotYetPorted, OsAction::Undo).disabled(true),
            MenuItem::os_action("Redo", NotYetPorted, OsAction::Redo).disabled(true),
            MenuItem::separator(),
            MenuItem::os_action("Cut", NotYetPorted, OsAction::Cut).disabled(true),
            MenuItem::os_action("Copy", NotYetPorted, OsAction::Copy).disabled(true),
            MenuItem::os_action("Paste", NotYetPorted, OsAction::Paste).disabled(true),
            MenuItem::separator(),
            todo("Find"),
            MenuItem::os_action("Select All", NotYetPorted, OsAction::SelectAll).disabled(true),
        ]),
        Menu::new("View").items([
            todo("Tool Windows"),
            MenuItem::submenu(Menu::new("Appearance").items([MenuItem::submenu(Menu::new("Theme").items([
                MenuItem::action("Islands Dark", UseIslandsDark).checked(theme == ISLANDS_DARK_ID),
                MenuItem::action("Islands Light", UseIslandsLight).checked(theme == ISLANDS_LIGHT_ID),
            ]))])),
            MenuItem::separator(),
            todo("Recent Files"),
        ]),
        Menu::new("Navigate").items([todo("Back"), todo("Forward"), MenuItem::separator(), todo("Search Everywhere")]),
        Menu::new("Code").items([todo("Generate…"), todo("Reformat Code"), todo("Optimize Imports")]),
        Menu::new("Refactor").items([todo("Refactor This…"), todo("Rename…")]),
        Menu::new("Build").items([todo("Build Project"), todo("Rebuild Project")]),
        Menu::new("Run").items([todo("Run…"), todo("Debug…"), todo("Edit Configurations…")]),
        Menu::new("Tools").items([todo("Tasks & Contexts")]),
        Menu::new("Git").items([todo("Commit…"), todo("Push…"), todo("Pull…")]),
        Menu::new("Window").items([todo("Store Current Layout as Default"), todo("Restore Default Layout")]),
        Menu::new("Help").items([todo("Find Action…"), todo("Keyboard Shortcuts PDF")]),
    ]);
}
