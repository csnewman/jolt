// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/util/ui/src/com/intellij/util/ui/AvatarUtils.kt (project initials and avatar)
// - platform/platform-impl/src/com/intellij/openapi/application/impl/islands/IslandsGradientPainter.kt
// - platform/platform-impl/src/com/intellij/ide/ProjectWindowCustomizerService.kt (gradient colors)
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/ToolbarComboButtonUI.kt (widget layout)
// - platform/platform-impl/src/com/intellij/openapi/wm/impl/headertoolbar/MainToolbar.kt (button borders)
// - platform/execution-impl/src/com/intellij/execution/ui/RedesignedRunWidget.kt (run widget layout)

//! The main toolbar across the top of the frame: on macOS it shares the window title bar with
//! the traffic lights. Left: project and branch widgets; right: run widget, search, settings.

use gpui::{
    AnyElement, App, Div, Edges, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Rgba, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};
use jolt_ui::current_theme::{main_toolbar, run_widget, window as window_theme};
use jolt_ui::icons::{general, run};
use jolt_ui::{ActionButton, ActiveTheme, Theme, icon};

/// Width kept free for the macOS window buttons (`macWindowButtonsGap`: 26 + 52).
const TRAFFIC_LIGHTS_WIDTH: f32 = if cfg!(target_os = "macos") { 78. } else { 0. };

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
        // The header leaves `macWindowButtonsGap` free; the left toolbar (`MainToolbarLeft`) starts
        // there, its widgets side by side.
        .child(div().w(px(TRAFFIC_LIGHTS_WIDTH)).flex_none())
        .child(combo_cell(
            "project-widget",
            theme,
            Some(project_avatar(&model.project_name, model.color_index(), theme).into_any_element()),
            model.project_name.clone(),
        ))
        .children(
            model.branch.clone().map(|branch| combo_cell("vcs-widget", theme, Some(icon(general::VCS).into_any_element()), branch)),
        )
        .child(div().flex_1())
        // The right toolbar (`MainToolbarRight`): the run widget (`RunToolbarMainActionGroup`) first,
        // then the right-aligned Search Everywhere and Settings buttons, flush with the window edge.
        .child(
            div()
                .flex()
                .flex_none()
                .pr(run_widget::TOOLBAR_RIGHT_INSET)
                .child(run_configuration_selector(theme, "Current File".into()))
                // Nothing is runnable yet, so Run and Debug show disabled, as they do for a file that
                // cannot run. The run widget draws its icons as strokes.
                .child(run_widget_button("run", run::RUN, theme, |b| b.stroke(run_color).disabled(true)))
                .child(run_widget_button("debug", run::DEBUG, theme, |b| b.stroke(run_color).disabled(true)))
                .child(run_widget_button("run-more", general::MORE_VERTICAL, theme, |b| b.stroke(icon_color)))
                // `InactiveStopActionPlaceholder`: an empty button as large as Stop, so the widget does
                // not change width when something starts.
                .child(cell(run_widget::button_insets(theme), div().w(run_widget::button_size(theme).width).h(run_widget::button_size(theme).height))),
        )
        .child(main_toolbar_button("search-everywhere", general::SEARCH_20, theme))
        .child(main_toolbar_button("settings", general::SETTINGS_20, theme))
}

/// Where the frame gradient peaks (`ProjectWidgetGradientLocationService`):
/// `WidgetPositionListeners.updatePosition` takes the widget's x, its margin and half the project
/// icon, leaving out the widget's border, so the peak is that far left of the icon's center.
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

/// A toolbar component with an empty `border` around its inner area, which its hover background
/// fills.
fn cell(border: Edges<Pixels>, inner: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .pt(border.top)
        .pb(border.bottom)
        .pl(border.left)
        .pr(border.right)
        .child(inner)
}

/// A main toolbar combo widget (`ToolbarComboButton` with `ToolbarComboButtonUI`). Its border is
/// `MainToolbar.Icon.insets`: `MyActionToolbarImpl` zeroes a copy's sides, but `JBEmptyBorder`
/// reads the theme value again, so the sides stay. Inside, the margin is
/// `MainToolbar.Dropdown.margin`, then the left icon, the text `iconTextGap` (6) after it and the
/// chevron `BEFORE_CHEVRON_GAP` (2) after the text.
fn combo_cell(id: &'static str, theme: &Theme, left_icon: Option<AnyElement>, text: SharedString) -> Div {
    const ICON_TEXT_GAP: f32 = 6.;
    let margin = main_toolbar::dropdown::border_insets(theme);
    let mut combo = dropdown(id, theme, margin, main_toolbar::button_size(theme));
    if let Some(left_icon) = left_icon {
        combo = combo.child(left_icon).child(div().w(px(ICON_TEXT_GAP)).flex_none());
    }
    cell(main_toolbar::icon_insets(theme), with_chevron(combo, text))
}

/// The run configuration selector (`RedesignedRunConfigurationSelector`, an `ActionButtonWithText`):
/// the run widget button border, its own margins, the text and the chevron.
fn run_configuration_selector(theme: &Theme, text: SharedString) -> Div {
    let combo = dropdown("run-configuration", theme, run_widget::selector_margins(theme), run_widget::button_size(theme).height);
    cell(run_widget::button_insets(theme), with_chevron(combo, text))
}

fn with_chevron(combo: Stateful<Div>, text: SharedString) -> Stateful<Div> {
    const BEFORE_CHEVRON_GAP: f32 = 2.;
    combo
        .child(div().whitespace_nowrap().child(text))
        .child(div().w(px(BEFORE_CHEVRON_GAP)).flex_none())
        .child(icon(general::CHEVRON_DOWN))
}

/// The inner area of a combo widget: rounded hover background, `margin` padding. Clicks on it do
/// not drag the window.
fn dropdown(id: &'static str, theme: &Theme, margin: Edges<Pixels>, height: Pixels) -> Stateful<Div> {
    let hover = main_toolbar::dropdown::hover_background(theme);
    let pressed = main_toolbar::dropdown::pressed_background(theme);
    div()
        .id(id)
        .h(height)
        .flex()
        .flex_none()
        .items_center()
        .pl(margin.left)
        .pr(margin.right)
        .rounded(main_toolbar::dropdown::radius(theme))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// A run widget button: the `RunWidget` button size inside the run widget button border.
fn run_widget_button(
    id: &'static str,
    path: &'static str,
    theme: &Theme,
    configure: impl FnOnce(ActionButton) -> ActionButton,
) -> Div {
    let button = ActionButton::new(id, path)
        .size(run_widget::button_size(theme).height)
        .radius(main_toolbar::button_radius(theme))
        .hover_background(main_toolbar::icon_hover_background(theme))
        .pressed_background(main_toolbar::icon_pressed_background(theme));
    cell(run_widget::button_insets(theme), configure(button))
}

/// A main toolbar button (`MyActionToolbarImpl`): the toolbar's minimum button size inside
/// `MainToolbar.Icon.insets`, with a 20px icon (`HeaderToolbarButtonLook`).
fn main_toolbar_button(id: &'static str, path: &'static str, theme: &Theme) -> Div {
    let button = ActionButton::new(id, path)
        .size(main_toolbar::button_size(theme))
        .icon_size(px(20.))
        .radius(main_toolbar::button_radius(theme))
        .hover_background(main_toolbar::icon_hover_background(theme))
        .pressed_background(main_toolbar::icon_pressed_background(theme));
    cell(main_toolbar::icon_insets(theme), button)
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
