// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/openapi/actionSystem/impl/ActionButton.java.

//! An icon-only toolbar button. Until the action system is ported it takes a click handler
//! directly instead of an `AnAction`.

use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::current_theme::action_button;
use crate::{ActiveTheme, icon};

type ClickHandler = std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement, Clone)]
pub struct ActionButton {
    id: ElementId,
    icon: SharedString,
    icon_size: Pixels,
    size: Option<Pixels>,
    radius: Option<Pixels>,
    hover_background: Option<Hsla>,
    pressed_background: Option<Hsla>,
    selected: Option<(Hsla, Hsla)>,
    pushed: Option<(Hsla, Hsla)>,
    disabled: bool,
    stroke: Option<Hsla>,
    dropdown: bool,
    on_click: Option<ClickHandler>,
}

impl ActionButton {
    pub fn new(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            icon_size: px(16.),
            size: None,
            radius: None,
            hover_background: None,
            pressed_background: None,
            selected: None,
            pushed: None,
            disabled: false,
            stroke: None,
            dropdown: false,
            on_click: None,
        }
    }

    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = size;
        self
    }

    /// The square size of the button. Defaults to the toolbar button size of the theme.
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = Some(size);
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = Some(radius);
        self
    }

    pub fn hover_background(mut self, color: Hsla) -> Self {
        self.hover_background = Some(color);
        self
    }

    pub fn pressed_background(mut self, color: Hsla) -> Self {
        self.pressed_background = Some(color);
        self
    }

    /// Shows the button as selected: a `background` fill with the icon stroked in `foreground`.
    pub fn selected(mut self, selected: bool, background: Hsla, foreground: Hsla) -> Self {
        self.selected = selected.then_some((background, foreground));
        self
    }

    /// Shows the button pushed (a `PUSHED` look): a `background` fill and a `border` line.
    pub fn pushed(mut self, pushed: bool, background: Hsla, border: Hsla) -> Self {
        self.pushed = pushed.then_some((background, border));
        self
    }

    /// Shows the button disabled, with the icon's disabled look, and ignores clicks.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Draws the icon as outlines in `color` (`toStrokeIcon`), as the run widget does.
    pub fn stroke(mut self, color: Hsla) -> Self {
        self.stroke = Some(color);
        self
    }

    /// Marks the button as opening a popup: a small triangle in the icon's bottom right corner
    /// (`ActionButtonLook.paintDownArrow`, one pixel right of and below the icon).
    pub fn dropdown(mut self, dropdown: bool) -> Self {
        self.dropdown = dropdown;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for ActionButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let radius = self.radius.unwrap_or_else(|| action_button::radius(theme));
        let hover = self.hover_background.unwrap_or_else(|| action_button::hover_background(theme));
        let pressed = self.pressed_background.unwrap_or_else(|| action_button::pressed_background(theme));
        // A toolbar's button (`ActionToolbarImpl`): the minimum button size and its insets, 26 by
        // 24, with the look's background and border inside the insets (`ActionButtonLook`). A
        // button given its own size (a stripe's, the main toolbar's) fills it.
        let (width, height, inset_x, inset_y) = match self.size {
            Some(size) => (size, size, px(0.), px(0.)),
            None => (
                px(crate::action_toolbar::BUTTON_WIDTH),
                px(crate::action_toolbar::BUTTON_HEIGHT),
                px(crate::action_toolbar::BUTTON_INSET_X),
                px(crate::action_toolbar::BUTTON_INSET_Y),
            ),
        };

        let mut icon = icon(self.icon).size(self.icon_size);
        if let Some(color) = self.stroke {
            icon = icon.stroke(color);
        }
        let group = SharedString::from(format!("action-button-{}", self.id));
        let mut look = div()
            .id(SharedString::from(format!("{group}-look")))
            .absolute()
            .left(inset_x)
            .right(inset_x)
            .top(inset_y)
            .bottom(inset_y)
            .rounded(radius);
        let mut button = div()
            .id(self.id)
            .group(group.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(width)
            .h(height);
        // The drop-down mark shows whether or not the button is enabled, dimmed with it
        // (`ActionButton.paintButtonLook`, `getEnableOrDisable`).
        let dropdown = self.dropdown;
        let icon_size = self.icon_size;
        let disabled = self.disabled;
        let with_mark = move |icon: crate::Icon| -> gpui::AnyElement {
            if !dropdown {
                return icon.into_any_element();
            }
            let mark = crate::icon(crate::icons::general::DROPDOWN).size(icon_size).disabled(disabled);
            div().relative().size(icon_size).child(icon).child(div().absolute().left(px(1.)).top(px(1.)).child(mark)).into_any_element()
        };
        // `getPopState`: a selected toggle is pushed even while disabled.
        if self.disabled {
            if let Some((background, border)) = self.pushed {
                button = button.child(look.bg(background).border_1().border_color(border));
            }
            return button.child(with_mark(icon.disabled(true)));
        }
        match (self.selected, self.pushed) {
            (Some((background, foreground)), _) => {
                look = look.bg(background);
                icon = icon.stroke(foreground);
            }
            (None, Some((background, border))) => {
                look = look.bg(background).border_1().border_color(border);
            }
            (None, None) => {
                look = look.group_hover(group.clone(), move |style| style.bg(hover)).group_active(group, move |style| style.bg(pressed));
            }
        }
        button = button.child(look);
        button = button.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        button.child(with_mark(icon))
    }
}
