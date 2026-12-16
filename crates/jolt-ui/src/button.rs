// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaButtonUI.java
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaButtonPainter.java

//! A push button (`DarculaButtonUI`): three pixels of focus room around a 28 pixel body with an
//! arc of 8, at least 72 wide. A regular button is an outline; the default button is filled; a
//! disabled one has a dimmer outline and text.

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div, px,
};

use crate::text_metrics::java_string_width;
use crate::{ActiveTheme, FontMetrics, Theme};

/// The focus room around the body (`DarculaButtonPainter.getBorderInsets`).
pub const INSETS: f32 = 3.;
/// `Button.minimumSize` 72x28 plus the insets.
pub const MIN_WIDTH: f32 = 78.;
pub const HEIGHT: f32 = 34.;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    /// An icon in place of the text, in a square button (`FixedSizeButton`).
    icon: Option<SharedString>,
    /// A width the button grows to, as a preferred size set on it.
    min_width: f32,
    default: bool,
    enabled: bool,
    /// Colors set on the button (`JButton.backgroundColor`, `JButton.borderColor` and
    /// `JButton.textColor`), in place of the theme's.
    custom: Option<Colors>,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), icon: None, min_width: 0., default: false, enabled: true, custom: None, on_click: None }
    }

    /// A square button with an icon (`FixedSizeButton`, as a browse button: `General.Ellipsis`).
    pub fn icon(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Self {
        Self { icon: Some(icon.into()), ..Self::new(id, "") }
    }

    /// The dialog's default button (`DEFAULT_ACTION`), filled.
    pub fn default_button(mut self, default: bool) -> Self {
        self.default = default;
        self
    }

    /// At least `width` wide (`setPreferredSize` on a wider button).
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Paints the body in `background` within a `border` ring and the text in `foreground`, as the
    /// client properties `DarculaButtonUI` and `DarculaButtonPainter` read (`JButton.backgroundColor`,
    /// `JButton.borderColor`, `JButton.textColor`).
    pub fn colors(mut self, background: gpui::Hsla, border: gpui::Hsla, foreground: gpui::Hsla) -> Self {
        self.custom = Some(Colors { border, fill: Some(background), text: foreground });
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// `DarculaButtonUI.getPreferredSize`: 14 pixels each side of the text, at least 78.
    pub fn width(label: &str, window: &Window, cx: &App) -> f32 {
        let theme = cx.theme();
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let text = f32::from(java_string_width(label, &font, theme.ui_font_size, window));
        (14. * 2. + text + 2. * INSETS).max(MIN_WIDTH)
    }
}

#[derive(Clone, Copy)]
struct Colors {
    border: gpui::Hsla,
    fill: Option<gpui::Hsla>,
    text: gpui::Hsla,
}

fn colors(theme: &Theme, default: bool, enabled: bool) -> Colors {
    if !enabled {
        return Colors {
            border: theme.color_or("Button.disabledBorderColor", 0x33353B),
            fill: None,
            text: theme.color_or("Button.disabledText", 0x4C4F56),
        };
    }
    if default {
        Colors {
            border: theme.color_or("Button.default.startBorderColor", 0x3871E1),
            fill: Some(theme.color_or("Button.default.startBackground", 0x3871E1)),
            text: theme.color_or("Button.default.foreground", 0xFFFFFF),
        }
    } else {
        Colors {
            border: theme.color_or("Button.startBorderColor", 0x40434A),
            // `Button.startBackground` is transparent in the New UI themes.
            fill: None,
            text: theme.color_or("Button.foreground", 0xD1D3D9),
        }
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let width = if self.icon.is_some() { HEIGHT } else { Self::width(&self.label, window, cx).max(self.min_width) };
        let theme = cx.theme();
        let colors = match self.custom {
            Some(custom) if self.enabled => custom,
            _ => colors(theme, self.default, self.enabled),
        };
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let metrics = FontMetrics::new(&theme.ui_font_family, size, gpui::FontWeight::NORMAL, cx);
        let text_width = f32::from(java_string_width(&self.label, &font, size, window));
        // `BasicButtonUI` lays the text out centered in the body (72x28 at 3,3), halving each
        // width as an int.
        let body_width = width - 2. * INSETS;
        let text_x = INSETS + ((body_width as i32) / 2 - (text_width as i32) / 2) as f32;
        // ...and its height the same way (`layoutCompoundLabel`).
        let baseline = metrics.label_baseline(INSETS as i32, 28);

        let mut body = div()
            .absolute()
            .left(px(INSETS))
            .top(px(INSETS))
            .w(px(body_width))
            .h(px(28.))
            .rounded(px(4.))
            .border_1()
            .border_color(colors.border);
        if let Some(fill) = colors.fill {
            body = body.bg(fill);
        }
        let mut button = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(HEIGHT))
            .child(body)
            .children(self.icon.clone().map(|icon| {
                // `BasicButtonUI` centers the icon in the body.
                let offset = INSETS + ((28 - 16) / 2) as f32;
                div().absolute().left(px(offset)).top(px(offset)).child(crate::icon(icon).disabled(!self.enabled))
            }))
            .child(
                div()
                    .absolute()
                    .left(px(text_x))
                    .top(metrics.top_for_baseline(baseline))
                    .h(metrics.line_height())
                    .line_height(metrics.line_height())
                    .font(font)
                    .text_size(size)
                    .text_color(colors.text)
                    .whitespace_nowrap()
                    .child(self.label),
            );
        if self.enabled {
            button = button.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
            if let Some(handler) = self.on_click {
                button = button.on_click(handler);
            }
        }
        button
    }
}

/// The help button (`JButton.buttonType = help`): a 22 pixel circle outline with the help icon,
/// in 28 pixels.
#[derive(IntoElement)]
pub struct HelpButton {
    id: ElementId,
}

impl HelpButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into() }
    }
}

impl RenderOnce for HelpButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let border = cx.theme().color_or("Button.startBorderColor", 0x40434A);
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .size(px(28.))
            .child(div().absolute().left(px(3.)).top(px(3.)).size(px(22.)).rounded_full().border_1().border_color(border))
            .child(div().absolute().left(px(6.)).top(px(6.)).child(crate::icon("expui/general/help.svg")))
    }
}
