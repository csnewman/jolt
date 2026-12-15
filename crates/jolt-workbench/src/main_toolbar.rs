// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/util/ui/src/com/intellij/util/ui/AvatarUtils.kt (project initials and avatar)
// - platform/platform-impl/src/com/intellij/openapi/application/impl/islands/IslandsGradientPainter.kt
// - platform/platform-impl/src/com/intellij/ide/ProjectWindowCustomizerService.kt (gradient colors)
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/ToolbarComboButtonUI.kt (widget layout)

//! The main toolbar across the top of the frame: on macOS it shares the window title bar with
//! the traffic lights. Left: project and branch widgets; right: run widget, search, settings.

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Rgba, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};
use jolt_ui::current_theme::{main_toolbar, run_widget, window as window_theme};
use jolt_ui::icons::{general, run};
use jolt_ui::{ActionButton, ActiveTheme, Theme, icon};

/// Width kept free for the macOS window buttons (`macWindowButtonsGap`: 26 + 52).
const TRAFFIC_LIGHTS_WIDTH: f32 = if cfg!(target_os = "macos") { 78. } else { 0. };

/// Space between the toolbar's widgets (`MainToolbar`'s `HorizontalLayout` gap).
const LAYOUT_GAP: f32 = 10.;

/// Space before the first widget of the left group.
const LEFT_GROUP_INSET: f32 = 5.;

/// `ide.project.icon.size`.
const PROJECT_ICON_SIZE: f32 = 20.;

pub struct MainToolbarModel {
    pub project_name: SharedString,
    pub branch: Option<SharedString>,
}

impl MainToolbarModel {
    /// The project's color, 1 to 9 (`RecentProject.Color<n>`). IntelliJ hands each new project the
    /// next color and remembers it; until Jolt stores project settings, the name picks the color.
    pub fn color_index(&self) -> usize {
        let hash = self.project_name.bytes().fold(0u32, |hash, b| hash.wrapping_mul(31).wrapping_add(b as u32));
        (hash % 9) as usize + 1
    }
}

pub fn render(model: &MainToolbarModel, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let active = window.is_window_active();
    let run_color = run_widget::run_icon_color(theme);
    let icon_color = run_widget::icon_color(theme);

    div()
        .id("main-toolbar")
        .h(main_toolbar::height(theme))
        .flex_none()
        .flex()
        .items_center()
        // With Islands the frame gradient shows through the toolbar.
        .when(!theme.is_islands(), |d| d.bg(main_toolbar::background(theme, active)))
        .text_color(main_toolbar::foreground(theme))
        .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
            if event.click_count == 2 {
                window.titlebar_double_click();
            } else {
                window.start_window_move();
            }
        })
        .child(div().w(px(TRAFFIC_LIGHTS_WIDTH + LEFT_GROUP_INSET)).flex_none())
        .child(
            combo("project-widget", theme, Some(project_avatar(&model.project_name, model.color_index(), theme).into_any_element()), model.project_name.clone()),
        )
        .children(model.branch.clone().map(|branch| {
            div().flex().flex_none().child(div().w(px(LAYOUT_GAP))).child(
                combo("vcs-widget", theme, Some(icon(general::VCS).into_any_element()), branch),
            )
        }))
        .child(div().flex_1())
        // The run widget (`RunToolbarMainActionGroup`): configuration selector, then the executor
        // buttons, more actions, and a hidden placeholder that keeps room for the Stop button so the
        // toolbar does not shift when something starts (`InactiveStopActionPlaceholder`).
        .child(combo("run-widget", theme, None, "Current File".into()))
        // Nothing is runnable yet, so Run and Debug show disabled, as they do for a file that
        // cannot run.
        // The run widget draws its icons as strokes (`RedesignedRunWidget`).
        .child(toolbar_button("run", run::RUN, RUN_WIDGET_CELL, theme, |b| b.stroke(run_color).disabled(true)))
        .child(toolbar_button("debug", run::DEBUG, RUN_WIDGET_CELL, theme, |b| b.stroke(run_color).disabled(true)))
        .child(toolbar_button("run-more", general::MORE_VERTICAL, RUN_WIDGET_CELL, theme, |b| b.stroke(icon_color)))
        .child(div().w(px(STOP_PLACEHOLDER_AND_GAP)).flex_none())
        .child(toolbar_button("search-everywhere", general::SEARCH_20, ICON_CELL, theme, |b| b.icon_size(px(20.))))
        .child(toolbar_button("settings", general::SETTINGS_20, ICON_CELL, theme, |b| b.icon_size(px(20.))))
}

/// The width of a main toolbar icon button with its `MainToolbar.Icon.insets` (5 each side).
const ICON_CELL: f32 = 40.;

/// The width of a run widget button.
const RUN_WIDGET_CELL: f32 = 34.;

/// The hidden Stop placeholder and the gap to the next group, as wide as IntelliJ lays them out.
const STOP_PLACEHOLDER_AND_GAP: f32 = 50.;

/// Where the project widget's icon is centered, which is where the frame gradient peaks
/// (`ProjectWidgetGradientLocationService`).
pub fn project_icon_center(theme: &Theme) -> Pixels {
    px(TRAFFIC_LIGHTS_WIDTH) + main_toolbar::dropdown::border_insets(theme).left + px(PROJECT_ICON_SIZE / 2.)
}

/// The Islands frame gradient (`IslandsGradientPainter.doGradientPaint`): behind the toolbar and
/// the stripes, the window color brightens toward the project color, which peaks below the
/// project icon and fades out to the right over `RecentProject.MainToolbarGradient.width` and
/// downward over its `height`.
///
/// IntelliJ renders this into an image per pixel (`renderFrameGradientImage`): each pixel is the
/// horizontal two-segment ramp blended toward the window color by its height. Here the ramp is two
/// horizontal gradients and the downward fade a vertical gradient over them, which is the same
/// interpolation.
pub fn project_gradient(model: &MainToolbarModel, theme: &Theme) -> Option<AnyElement> {
    let center = theme.color_opt(&format!("RecentProject.Color{}.MainToolbarGradientStart", model.color_index()))?;
    let main = window_theme::background(theme);
    let blended = blend(main, center, 0.85 * center.a);
    let center_x = project_icon_center(theme);
    let length = px(theme.int("RecentProject.MainToolbarGradient.width", 700) as f32);
    let height = px(theme.int("RecentProject.MainToolbarGradient.height", 200) as f32);

    let layer = || div().absolute().top_0().h(height);
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(layer().left_0().w(center_x).bg(linear_gradient(
                90.,
                linear_color_stop(main, 0.),
                linear_color_stop(blended, 1.),
            )))
            .child(layer().left(center_x).w(length).bg(linear_gradient(
                90.,
                linear_color_stop(blended, 0.),
                linear_color_stop(main, 1.),
            )))
            .child(layer().left_0().w(center_x + length).bg(linear_gradient(
                180.,
                linear_color_stop(main.opacity(0.), 0.),
                linear_color_stop(main, 1.),
            )))
            .into_any_element(),
    )
}

/// `ColorUtil.blendColorsInRgb`: `from` moved `ratio` of the way to `to`, opaque.
fn blend(from: Hsla, to: Hsla, ratio: f32) -> Hsla {
    let (a, b) = (from.to_rgb(), to.to_rgb());
    let mix = |x: f32, y: f32| x + (y - x) * ratio;
    Rgba { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: 1. }.into()
}

/// A toolbar combo widget (`ToolbarComboButtonUI`): the left icon, the text `iconTextGap` (6) after
/// it, and the chevron `BEFORE_CHEVRON_GAP` (2) after the text.
fn combo(id: &'static str, theme: &Theme, left_icon: Option<AnyElement>, text: SharedString) -> Stateful<Div> {
    const ICON_TEXT_GAP: f32 = 6.;
    const BEFORE_CHEVRON_GAP: f32 = 2.;
    let mut combo = dropdown(id, theme);
    if let Some(left_icon) = left_icon {
        combo = combo.child(left_icon).child(div().w(px(ICON_TEXT_GAP)).flex_none());
    }
    combo
        .child(div().whitespace_nowrap().child(text))
        .child(div().w(px(BEFORE_CHEVRON_GAP)).flex_none())
        .child(icon(general::CHEVRON_DOWN))
}

/// The frame of a toolbar combo widget: rounded hover background, `MainToolbar.Dropdown.borderInsets`
/// padding. Clicks on it do not drag the window.
fn dropdown(id: &'static str, theme: &Theme) -> Stateful<Div> {
    let insets = main_toolbar::dropdown::border_insets(theme);
    // Like the icon buttons, combo widgets sit within `MainToolbar.Icon.insets` vertically.
    let icon_insets = theme.insets("MainToolbar.Icon.insets", jolt_ui::Insets::all(5));
    let hover = main_toolbar::dropdown::hover_background(theme);
    let pressed = main_toolbar::dropdown::pressed_background(theme);
    div()
        .id(id)
        .h(main_toolbar::button_size(theme))
        .flex()
        .flex_none()
        .items_center()
        .pl(insets.left)
        .pr(insets.right)
        .mt(icon_insets.top - icon_insets.bottom)
        .rounded(main_toolbar::dropdown::radius(theme))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// An icon button in a cell `width` wide. Vertically the button sits within
/// `MainToolbar.Icon.insets` (6 above, 4 below in Islands), so it is one pixel below center.
fn toolbar_button(
    id: &'static str,
    path: &'static str,
    width: f32,
    theme: &Theme,
    configure: impl FnOnce(ActionButton) -> ActionButton,
) -> impl IntoElement {
    let size = main_toolbar::button_size(theme);
    let insets = theme.insets("MainToolbar.Icon.insets", jolt_ui::Insets::all(5));
    let button = ActionButton::new(id, path)
        .size(size)
        .radius(main_toolbar::button_radius(theme))
        .hover_background(main_toolbar::icon_hover_background(theme))
        .pressed_background(main_toolbar::icon_pressed_background(theme));
    div()
        .w(px(width))
        .h(main_toolbar::height(theme))
        .flex_none()
        .flex()
        .justify_center()
        .pt(insets.top)
        .pb(insets.bottom)
        .child(configure(button))
}

/// The project icon (`AvatarUtils.generateColoredAvatar`): a square with corners of 0.4 of its
/// size, a diagonal gradient from the bottom left (the palette's end color) to the top right (its
/// start color), and the initials in white demibold monospace at 13/20 of the size.
fn project_avatar(name: &str, color: usize, theme: &Theme) -> impl IntoElement + use<> {
    let start = theme.color_or(&format!("RecentProject.Color{color}.Avatar.Start"), 0xCE443C);
    let end = theme.color_or(&format!("RecentProject.Color{color}.Avatar.End"), 0xE77E41);
    let size = PROJECT_ICON_SIZE;
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.4 / 2.))
        .bg(linear_gradient(45., linear_color_stop(end, 0.), linear_color_stop(start, 1.)))
        .text_color(gpui::white())
        .font_family(theme.editor_font_family.clone())
        .text_size(px((13. * size / 20.).floor()))
        .font_weight(FontWeight::SEMIBOLD)
        .child(initials(name))
}

/// Port of `AvatarUtils.initials`: two camel-case initials (`MyProject` is `MP`), else the first
/// letters of the first and last words split on spaces, commas, dashes, underscores or dots
/// (`intellij-community` is `IC`), else the single initial (`jolt` is `J`).
fn initials(text: &str) -> String {
    let filtered = text.trim();
    let camel_case = from_camel_case(text);
    if camel_case.chars().count() == 2 {
        return camel_case;
    }
    let delimiters: [&[char]; 6] = [&[' '], &[','], &['-'], &['_'], &['.'], &['`', '\'', '"']];
    let words = delimiters.iter().find_map(|delimiters| split_at_least_two_non_empty(filtered, delimiters));
    match words {
        Some(words) => {
            let first = words.first().and_then(|w| w.chars().next());
            let last = words.last().and_then(|w| w.chars().next());
            first.into_iter().chain(last).collect::<String>().to_uppercase()
        }
        None => camel_case,
    }
}

fn split_at_least_two_non_empty(text: &str, delimiters: &[char]) -> Option<Vec<String>> {
    let words: Vec<String> = text
        .split(delimiters)
        .map(|word| word.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect();
    (words.len() >= 2).then_some(words)
}

/// `generateFromCamelCase`: from the first letter, the run of letters and digits, keeping the
/// first character and the upper-case ones, at most two.
fn from_camel_case(text: &str) -> String {
    text.chars()
        .skip_while(|c| !c.is_alphabetic())
        .take_while(|c| c.is_alphanumeric())
        .enumerate()
        .filter(|(index, c)| *index == 0 || c.is_uppercase())
        .map(|(_, c)| c)
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_follow_avatar_utils() {
        assert_eq!(initials("jolt"), "J");
        assert_eq!(initials("MyProject"), "MP");
        assert_eq!(initials("intellij-community"), "IC");
        assert_eq!(initials("John-Smith-Harris"), "JH");
        assert_eq!(initials("My-Project"), "MP");
    }
}
