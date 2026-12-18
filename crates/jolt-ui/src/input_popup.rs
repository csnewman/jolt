// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/ide/ui/newItemPopup/NewItemPopupUtil.java
// - platform/platform-impl/src/com/intellij/ide/ui/newItemPopup/NewItemSimplePopupPanel.java
// - platform/platform-api/src/com/intellij/openapi/ui/ComponentValidator.java (the hint)
// - platform/platform-impl/src/com/intellij/ide/ui/laf/darcula/ui/DarculaTextBorder.java (the error outline)

//! The popup that asks for a new item's name (`NewItemPopupUtil.createNewItemPopup` with
//! `NewItemSimplePopupPanel`): a title, a borderless field with "Name" in it until something is
//! typed, centered in the window. Enter checks the name and applies it, or shows why not; Escape
//! or a click outside cancels.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, px,
};

use crate::popup_menu::popup_frame;
use crate::text_field::{TextField, TextFieldEvent};
use crate::text_metrics::java_string_width;
use crate::title_panel::TitlePanel;
use crate::{ActiveTheme, FontMetrics, PerformAction};

/// The field's height in the New UI, its columns (`setColumns(30)`) and its left inset.
const FIELD_HEIGHT: f32 = 32.;
const COLUMNS: f32 = 30.;
const FIELD_INSET: f32 = 13.;
/// Darcula's margin for text fields, after the left inset.
const MARGIN: f32 = 6.;
/// `Popup.Body.bottomInsetNoAd`.
const BOTTOM_INSET: f32 = 8.;
/// Darcula's text border insets (its `BW` and `LW`), which `ErrorBorder` adds while there is an
/// error, and the outline it paints then: 2 pixels wide, 2 pixels in, rounded by `Component.arc`.
const ERROR_INSET: f32 = 3.;
const OUTLINE_INSET: f32 = 2.;
const OUTLINE_WIDTH: f32 = 2.;
const OUTLINE_RADIUS: f32 = 4.;
/// The validation hint (`ComponentValidator.getBorder`, `empty(4, 8)`) and its gap above the field.
const HINT_TOP: f32 = 4.;
const HINT_SIDE: f32 = 8.;
const HINT_GAP: f32 = 6.;
/// `ValidationTooltip.maxWidth`.
const HINT_MAX_WIDTH: f32 = 384.;

pub enum InputPopupEvent {
    Applied(String),
    Dismissed,
}

/// What a validator says about a name (`InputValidatorEx.getErrorText`, `getWarningText`).
#[derive(Clone)]
pub enum InputMessage {
    /// The name cannot be applied.
    Error(SharedString),
    /// The name can be applied, but probably should not be.
    Warning(SharedString),
}

type Validator = Box<dyn Fn(&str) -> Option<InputMessage>>;

pub struct InputPopup {
    title: SharedString,
    field: Entity<TextField>,
    /// What is wrong with the name (`setError`, `setWarning`).
    message: Option<InputMessage>,
    /// The message follows the name as it is typed, rather than showing on Enter and going once
    /// the name changes.
    live: bool,
    validate: Validator,
    _subscription: Subscription,
}

impl EventEmitter<InputPopupEvent> for InputPopup {}

impl Focusable for InputPopup {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl InputPopup {
    /// A popup titled `title` whose name `validate` checks, on Enter or, if `live`, as it is typed.
    pub fn new(
        title: impl Into<SharedString>,
        live: bool,
        validate: impl Fn(&str) -> Option<InputMessage> + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            let mut field = TextField::new(cx);
            field.set_empty_text("Name");
            field
        });
        // `DocumentAdapter.textChanged`.
        let subscription = cx.subscribe(&field, |this, field, _: &TextFieldEvent, cx| {
            this.message = if this.live { (this.validate)(field.read(cx).text()) } else { None };
            cx.notify();
        });
        Self { title: title.into(), field, message: None, live, validate: Box::new(validate), _subscription: subscription }
    }

    pub fn initial_value(&self, value: &str, cx: &mut App) {
        self.field.update(cx, |field, cx| {
            field.set_empty_text("");
            field.set_text(value, cx)
        });
    }

    fn perform(&mut self, action: &PerformAction, _: &mut Window, cx: &mut Context<Self>) {
        match action.id.as_ref() {
            "EditorEnter" => {
                let name = self.field.read(cx).text().to_owned();
                // The validators refuse an empty name with nothing to say about it.
                if name.is_empty() {
                    return;
                }
                match (self.validate)(&name) {
                    Some(InputMessage::Error(error)) => {
                        self.message = Some(InputMessage::Error(error));
                        cx.notify();
                    }
                    _ => cx.emit(InputPopupEvent::Applied(name)),
                }
            }
            "EditorEscape" => cx.emit(InputPopupEvent::Dismissed),
            _ => cx.propagate(),
        }
    }

    /// The popup's size: the header, and the field 30 columns of "m" wide after its inset.
    fn size(&self, window: &Window, cx: &App) -> gpui::Size<f32> {
        let theme = cx.theme();
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let column = f32::from(java_string_width("m", &font, theme.ui_font_size, window));
        let title = TitlePanel::new(self.title.clone(), true).preferred_width(window, cx);
        gpui::size((FIELD_INSET + COLUMNS * column).max(title), TitlePanel::height(cx) + FIELD_HEIGHT + BOTTOM_INSET)
    }
}

impl Render for InputPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = self.size(window, cx);
        let viewport = window.viewport_size();
        // `showCenteredInCurrentWindow`.
        let x = ((f32::from(viewport.width) - size.width) / 2.).floor();
        let y = ((f32::from(viewport.height) - size.height) / 2.).floor();
        let focused = window.is_window_active() && self.field.read(cx).is_focused(window);
        let theme = cx.theme();
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let font_size = theme.ui_font_size;
        let background = theme.color_chain(&["NewClass.Panel.background", "Popup.background"], 0x26282C);
        let header = TitlePanel::height(cx);
        let title = TitlePanel::new(self.title.clone(), true).render(size.width, window, cx);
        let warning = matches!(self.message, Some(InputMessage::Warning(_)));
        // `JBUI.CurrentTheme.Focus.errorColor` and `warningColor`.
        let outline = match (warning, focused) {
            (false, true) => theme.color_or("Component.errorFocusColor", 0x9C4E4E),
            (false, false) => theme.color_or("Component.inactiveErrorFocusColor", 0x5E3838),
            (true, true) => theme.color_or("Component.warningFocusColor", 0xC29A50),
            (true, false) => theme.color_or("Component.inactiveWarningFocusColor", 0x5E4D33),
        };
        // With a message the field takes Darcula's border insets too (`ErrorBorder`).
        let inset = if self.message.is_some() { ERROR_INSET } else { 0. };
        let field = div()
            .relative()
            .h(px(FIELD_HEIGHT))
            .w_full()
            .when(self.message.is_some(), |field| {
                // The outline `DarculaTextBorder` paints.
                field.child(
                    div().absolute().inset(px(OUTLINE_INSET)).rounded(px(OUTLINE_RADIUS)).border(px(OUTLINE_WIDTH)).border_color(outline),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(inset))
                    .bottom(px(inset))
                    .left(px(FIELD_INSET + inset + MARGIN))
                    .right(px(inset + MARGIN))
                    .child(self.field.clone()),
            );
        let hint = self.message.clone().map(|message| {
            let theme = cx.theme();
            let metrics = FontMetrics::new(&theme.ui_font_family, font_size, FontWeight::NORMAL, cx);
            let (error, hint_background, hint_border, hint_foreground) = match message {
                InputMessage::Error(error) => (
                    error,
                    theme.color_or("ValidationTooltip.errorBackground", 0x5E3838),
                    theme.color_or("ValidationTooltip.errorBorderColor", 0xBD5757),
                    theme.color_chain(&["ValidationTooltip.errorForeground", "Label.foreground"], 0xD1D3D9),
                ),
                InputMessage::Warning(warning) => (
                    warning,
                    theme.color_or("ValidationTooltip.warningBackground", 0x5E4D33),
                    theme.color_or("ValidationTooltip.warningBorderColor", 0x9E7A3D),
                    theme.color_chain(&["ValidationTooltip.warningForeground", "Label.foreground"], 0xD1D3D9),
                ),
            };
            // `convertMessage`: a message wider than the maximum wraps at it.
            let text_width = f32::from(java_string_width(&error, &font, font_size, window));
            let wraps = text_width > HINT_MAX_WIDTH;
            // The pane's preferred width counts the caret's (`BasicTextUI.getPreferredSize`).
            let width = HINT_SIDE + text_width.min(HINT_MAX_WIDTH) + HINT_SIDE + 1.;
            // `setMessage`: the hint's bottom 6 pixels above the field's text area.
            let bottom = y + header + inset - HINT_GAP;
            let (frame, border) = popup_frame(hint_background, cx);
            div().absolute().left(px(x)).bottom(viewport.height - px(bottom)).child(
                frame.border_color(hint_border).w(px(width)).font(font.clone()).text_size(font_size).child(
                    div()
                        .m(px(-border))
                        .w(px(width))
                        .px(px(HINT_SIDE))
                        .py(px(HINT_TOP))
                        .line_height(px(metrics.height as f32))
                        .text_color(hint_foreground)
                        .when(!wraps, |text| text.whitespace_nowrap())
                        .child(error),
                ),
            )
        });
        let (frame, border) = popup_frame(background, cx);
        div()
            .key_context("InputPopup")
            .on_action(cx.listener(Self::perform))
            .size_full()
            .relative()
            .child(
                div().absolute().left(px(x)).top(px(y)).child(
                    frame
                        .w(px(size.width))
                        .h(px(size.height))
                        .font(font.clone())
                        .text_size(font_size)
                        .child(div().ml(px(-border)).mt(px(-border)).w(px(size.width)).child(title).child(field)),
                ),
            )
            .children(hint)
    }
}
