//! The main menu's presentation of the workbench's actions (`AnAction.update` with the main
//! menu's data context): what the active project's repository allows, read when a project window
//! becomes active or its repository changes, after which the app rebuilds its menu bar.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{App, AppContext as _, Global};
use jolt_ui::popup_menu::{MenuIcon, MenuItem};

use crate::context_menus::FileContext;

/// The active project's root and what the menu's actions see there.
#[derive(Default)]
struct MainMenuContext {
    root: Option<PathBuf>,
    context: Option<Rc<FileContext>>,
}

impl Global for MainMenuContext {}

/// How the app rebuilds its menu bar once the context changes.
pub struct RefreshMenus(pub Rc<dyn Fn(&mut App)>);

impl Global for RefreshMenus {}

/// An action as the main menu shows it.
pub struct MenuPresentation {
    pub visible: bool,
    pub enabled: bool,
    pub text: String,
}

/// The presentation of an action the workbench runs, or none for one it doesn't know.
pub fn present_main_menu(id: &str, text: &str, cx: &App) -> Option<MenuPresentation> {
    let context = cx.try_global::<MainMenuContext>()?.context.clone()?;
    let mut item = MenuItem {
        id: id.to_owned().into(),
        text: text.to_owned().into(),
        shortcut: None,
        enabled: false,
        icon: MenuIcon::None,
        submenu: None,
    };
    let visible = crate::context_menus::present_main_menu(&mut item, &context)?;
    Some(MenuPresentation { visible, enabled: item.enabled, text: item.text.to_string() })
}

/// Reads the project's repository state in the background, then has the menu bar rebuilt.
pub(crate) fn refresh(root: PathBuf, cx: &mut App) {
    let staging = crate::VcsSettings::get(cx).staging_area;
    let read = {
        let root = root.clone();
        cx.background_spawn(async move { FileContext::read(&root, false, staging) })
    };
    cx.spawn(async move |cx| {
        let context = read.await;
        cx.update(|cx| {
            let state = cx.default_global::<MainMenuContext>();
            state.root = Some(root);
            state.context = Some(Rc::new(context));
            if let Some(refresh) = cx.try_global::<RefreshMenus>().map(|refresh| refresh.0.clone()) {
                refresh(cx);
            }
        });
    })
    .detach();
}
