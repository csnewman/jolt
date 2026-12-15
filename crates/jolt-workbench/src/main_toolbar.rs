//! The main toolbar across the top of the frame: on macOS it shares the window title bar with
//! the traffic lights. Left: project and branch widgets; right: run widget, search, settings.

use gpui::{
    App, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    linear_color_stop, linear_gradient, px,
};
use jolt_ui::current_theme::main_toolbar;
use jolt_ui::icons::{general, run};
use jolt_ui::{ActionButton, ActiveTheme, Theme, icon};

/// Width kept free for the macOS traffic lights.
const TRAFFIC_LIGHTS_WIDTH: f32 = 76.;

pub struct MainToolbarModel {
    pub project_name: SharedString,
    pub branch: Option<SharedString>,
}

pub fn render(model: &MainToolbarModel, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let active = window.is_window_active();
    let project_color = project_color_index(&model.project_name);
    let gradient_start = theme
        .color_opt(&format!("RecentProject.Color{project_color}.MainToolbarGradientStart"))
        .unwrap_or(gpui::transparent_black());

    div()
        .id("main-toolbar")
        .h(main_toolbar::height(theme))
        .flex_none()
        .flex()
        .items_center()
        .bg(main_toolbar::background(theme, active))
        // The Islands theme washes the toolbar with the project color, fading out to the right.
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(px(theme.int("RecentProject.MainToolbarGradient.width", 600) as f32))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(gradient_start.opacity(0.55), 0.),
                    linear_color_stop(gradient_start.opacity(0.), 1.),
                )),
        )
        .text_color(main_toolbar::foreground(theme))
        .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
            if event.click_count == 2 {
                window.titlebar_double_click();
            } else {
                window.start_window_move();
            }
        })
        .when_mac(|d| d.child(div().w(px(TRAFFIC_LIGHTS_WIDTH)).flex_none()))
        .child(
            dropdown("project-widget", theme)
                .child(project_avatar(&model.project_name, project_color, theme))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(model.project_name.clone()))
                .child(icon(general::CHEVRON_DOWN)),
        )
        .children(model.branch.clone().map(|branch| {
            dropdown("vcs-widget", theme)
                .child(icon(general::VCS))
                .child(branch)
                .child(icon(general::CHEVRON_DOWN))
        }))
        .child(div().flex_1())
        .child(
            dropdown("run-widget", theme)
                .child("Current File")
                .child(icon(general::CHEVRON_DOWN)),
        )
        .child(toolbar_button("run", run::RUN, theme))
        .child(toolbar_button("debug", run::DEBUG, theme))
        .child(toolbar_button("run-more", general::MORE_VERTICAL, theme))
        .child(div().w(px(8.)))
        .child(toolbar_button("search-everywhere", general::SEARCH_20, theme).icon_size(px(20.)))
        .child(toolbar_button("settings", general::SETTINGS_20, theme).icon_size(px(20.)))
        .child(div().w(px(8.)))
}

trait WhenMac {
    fn when_mac(self, f: impl FnOnce(Self) -> Self) -> Self
    where
        Self: Sized;
}

impl WhenMac for Stateful<Div> {
    fn when_mac(self, f: impl FnOnce(Self) -> Self) -> Self {
        if cfg!(target_os = "macos") { f(self) } else { self }
    }
}

/// A toolbar combo-box widget: rounded hover background, `MainToolbar.Dropdown.borderInsets`
/// padding. Clicks on it do not drag the window.
fn dropdown(id: &'static str, theme: &Theme) -> Stateful<Div> {
    let insets = main_toolbar::dropdown::border_insets(theme);
    let hover = main_toolbar::dropdown::hover_background(theme);
    let pressed = main_toolbar::dropdown::pressed_background(theme);
    div()
        .id(id)
        .h(main_toolbar::button_size(theme))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .pl(insets.left)
        .pr(insets.right)
        .rounded(main_toolbar::dropdown::radius(theme))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn toolbar_button(id: &'static str, path: &'static str, theme: &Theme) -> ActionButton {
    ActionButton::new(id, path)
        .size(main_toolbar::button_size(theme))
        .radius(main_toolbar::button_radius(theme))
        .hover_background(main_toolbar::icon_hover_background(theme))
        .pressed_background(main_toolbar::icon_pressed_background(theme))
}

/// The project's colored square with its initials (`ProjectIcon` in the recent projects list).
fn project_avatar(name: &str, color: usize, theme: &Theme) -> impl IntoElement + use<> {
    let start = theme.color_or(&format!("RecentProject.Color{color}.Avatar.Start"), 0xE08855);
    let end = theme.color_or(&format!("RecentProject.Color{color}.Avatar.End"), 0xE9806F);
    div()
        .size(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(linear_gradient(135., linear_color_stop(start, 0.), linear_color_stop(end, 1.)))
        .text_color(gpui::white())
        .text_size(px(10.))
        .font_weight(FontWeight::BOLD)
        .child(project_initials(name))
}

/// Up to two letters: the first letters of the first two words, or the first two letters of a
/// single word.
fn project_initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let initials: String = match words.as_slice() {
        [] => String::new(),
        [word] => word.chars().take(2).collect(),
        [first, second, ..] => first.chars().take(1).chain(second.chars().take(1)).collect(),
    };
    initials.to_uppercase()
}

/// Which of the nine project colors (`RecentProject.Color1` to `Color9`) a project gets.
fn project_color_index(name: &str) -> usize {
    let hash = name.bytes().fold(0u32, |hash, byte| hash.wrapping_mul(31).wrapping_add(byte as u32));
    (hash % 9) as usize + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials() {
        assert_eq!(project_initials("jolt"), "JO");
        assert_eq!(project_initials("intellij-community"), "IC");
        assert_eq!(project_initials(""), "");
    }
}
