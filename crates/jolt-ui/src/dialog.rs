// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-api/src/com/intellij/openapi/ui/DialogWrapper.java
// - platform/platform-impl/src/com/intellij/openapi/ui/impl/DialogWrapperPeerImpl.java

//! A dialog (`DialogWrapper`): a window centered over the window it belongs to, its title in the
//! title bar, its content inside the content pane's insets, and the south panel under it: the help
//! button at the left and the actions at the right, in the order macOS gives them (the default
//! action last). Escape cancels; Enter performs the default action.

use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Pixels, Render, SharedString, Size, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, actions,
    div, point, px, size,
};

use crate::button::{Button, HelpButton};
use crate::{ActiveTheme, button};

/// The title bar's height on macOS, where the content fills the window under a transparent title
/// bar: `UIUtil.getTransparentTitleBarHeight`, `macOSWindow.Title.height`'s default since Big Sur,
/// which `MacSystemTitleBarBorder` keeps as the root pane's top inset.
pub const TITLE_BAR_HEIGHT: f32 = 29.;
/// The content pane's border (`createContentPaneBorder`: `UIUtil.PANEL_REGULAR_INSETS`).
pub const INSET_X: f32 = 12.;
pub const INSET_Y: f32 = 8.;
/// `SouthPanel`'s top inset, and the gap between its buttons.
const SOUTH_TOP: f32 = 8.;
const BUTTON_GAP: f32 = 6.;
/// The help button's width (`createHelpButton`: a 28 pixel square in the buttons' height).
const HELP_WIDTH: f32 = 28.;
/// The error text's label insets (`ErrorText.createErrorTextBorder`: 16 above, 8 below, 1 each side).
const ERROR_TOP: f32 = 16.;
const ERROR_BOTTOM: f32 = 8.;
const ERROR_SIDE: f32 = 1.;

actions!(dialog, [CancelDialog, ConfirmDialog]);

const KEY_CONTEXT: &str = "Dialog";

/// Escape and Enter in a dialog (`DialogWrapper.registerKeyboardShortcuts`, the default button).
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CancelDialog, Some(KEY_CONTEXT)), KeyBinding::new("enter", ConfirmDialog, Some(KEY_CONTEXT))]);
}

/// An action of the south panel (`createActions`).
#[derive(Clone)]
pub struct DialogButton {
    pub label: SharedString,
    /// The default action (`DEFAULT_ACTION`), filled, and performed by Enter.
    pub default: bool,
    /// Whether the action is enabled, read as the dialog renders (`Action.setEnabled`).
    enabled: Option<std::rc::Rc<EnabledCheck>>,
}

type EnabledCheck = dyn Fn(&App) -> bool;
/// What is wrong with the dialog's input, read as it renders (`setErrorText`).
pub type ErrorCheck = dyn Fn(&App) -> Option<SharedString>;
/// Whether the dialog may close with a result, asked before it does (`doOKAction` keeping the
/// dialog open); it gets the dialog's window.
pub type CloseCheck = dyn Fn(DialogResult, &mut Window, &mut App) -> bool;

impl DialogButton {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), default: false, enabled: None }
    }

    pub fn default(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), default: true, enabled: None }
    }

    /// Enabled while `enabled` holds, as the content's state changes.
    pub fn enabled_when(mut self, enabled: impl Fn(&App) -> bool + 'static) -> Self {
        self.enabled = Some(std::rc::Rc::new(enabled));
        self
    }

    fn is_enabled(&self, cx: &App) -> bool {
        self.enabled.as_ref().is_none_or(|enabled| enabled(cx))
    }
}

/// How a dialog closed: by one of its buttons (its index), or cancelled (`CANCEL_EXIT_CODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogResult {
    Button(usize),
    Cancel,
}

type CloseHandler = Box<dyn FnOnce(DialogResult, &mut App)>;

pub struct DialogWrapper {
    title: SharedString,
    content: AnyView,
    buttons: Vec<DialogButton>,
    help: bool,
    error: Option<std::rc::Rc<ErrorCheck>>,
    before_close: Option<std::rc::Rc<CloseCheck>>,
    /// The window's size without an error, and whether it has grown to show one.
    size: Size<Pixels>,
    error_shown: bool,
    on_close: Option<CloseHandler>,
    focus_handle: FocusHandle,
}

impl Focusable for DialogWrapper {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// What a dialog shows.
pub struct DialogOptions {
    pub title: SharedString,
    pub content: AnyView,
    /// The content's preferred size (`getPreferredSize` of the north and center panels), which
    /// the dialog packs around.
    pub content_size: Size<f32>,
    pub buttons: Vec<DialogButton>,
    pub help: bool,
    /// The component that has the focus when the dialog opens (`getPreferredFocusedComponent`).
    pub focus: Option<FocusHandle>,
    /// The error to show above the buttons, if any; the dialog grows to show it.
    pub error: Option<std::rc::Rc<ErrorCheck>>,
    /// Asked before the dialog closes; it stays open when this says no.
    pub before_close: Option<std::rc::Rc<CloseCheck>>,
}

impl DialogWrapper {
    /// Opens a dialog over `parent` (`DialogWrapper.show`); `on_close` runs once it closes.
    pub fn open(options: DialogOptions, parent: &Window, on_close: impl FnOnce(DialogResult, &mut App) + 'static, cx: &mut App) {
        let content_size = options.content_size;
        let south_width = (if options.help { HELP_WIDTH } else { 0. })
            + options.buttons.iter().map(|button| Button::width(&button.label, parent, cx)).sum::<f32>()
            + BUTTON_GAP * options.buttons.len().saturating_sub(1) as f32;
        // `pack`: the content pane's preferred size, under the title bar.
        let width = content_size.width.max(south_width) + 2. * INSET_X;
        let height = TITLE_BAR_HEIGHT + INSET_Y + content_size.height + SOUTH_TOP + button::HEIGHT + INSET_Y;
        let window_size = size(px(width.ceil()), px(height.ceil()));
        // Centered over the parent window (`DialogWrapperPeerImpl.setLocationRelativeTo`).
        let mut bounds = Bounds::centered_at(parent.bounds().center(), window_size);
        bounds.origin = point(bounds.origin.x.round(), bounds.origin.y.round());
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(options.title.clone()),
                appears_transparent: true,
                // The system places the window buttons, as it does in a dialog's title bar row.
                traffic_light_position: None,
            }),
            window_min_size: Some(window_size),
            is_minimizable: false,
            ..Default::default()
        };
        let DialogOptions { title, content, buttons, help, focus, error, before_close, .. } = options;
        let on_close: CloseHandler = Box::new(on_close);
        cx.open_window(window_options, move |window, cx| {
            show_native_title(window);
            let dialog = cx.new(|cx| Self {
                title,
                content,
                buttons,
                help,
                error,
                before_close,
                size: window_size,
                error_shown: false,
                on_close: Some(on_close),
                focus_handle: cx.focus_handle(),
            });
            let focus = focus.unwrap_or_else(|| dialog.focus_handle(cx));
            window.focus(&focus, cx);
            dialog
        })
        .detach();
    }

    /// Closes the dialog with a result (`DialogWrapper.close`).
    pub fn close(&mut self, result: DialogResult, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(before_close) = self.before_close.clone()
            && !before_close(result, window, cx)
        {
            return;
        }
        if let Some(on_close) = self.on_close.take() {
            on_close(result, cx);
        }
        window.remove_window();
    }

    fn cancel(&mut self, _: &CancelDialog, window: &mut Window, cx: &mut Context<Self>) {
        self.close(DialogResult::Cancel, window, cx);
    }

    fn confirm(&mut self, _: &ConfirmDialog, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.buttons.iter().position(|button| button.default && button.is_enabled(cx)) {
            self.close(DialogResult::Button(index), window, cx);
        }
    }
}

/// The room a dialog keeps for the system title bar row (`MacSystemTitleBarBorder`), which macOS
/// draws over the content: the window buttons and the title, see [`show_native_title`]. The border
/// fills the row with the panel background, which the dialog's own background already is.
#[cfg(target_os = "macos")]
pub fn title_bar(_title: SharedString, _cx: &App) -> impl IntoElement {
    div().h(px(TITLE_BAR_HEIGHT)).w_full().flex_none()
}

/// Elsewhere the title is drawn here, centered in the row, until the window decorations of Linux
/// and Windows are ported.
#[cfg(not(target_os = "macos"))]
pub fn title_bar(title: SharedString, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .h(px(TITLE_BAR_HEIGHT))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .font_weight(FontWeight::BOLD)
        .text_color(theme.color_or("Label.foreground", 0xD1D3D9))
        .child(title)
}

/// Shows the window title that macOS draws in the title bar row. A dialog's title bar is
/// transparent and its content fills the window (`ToolbarServiceImpl.setTransparentTitleBar`), but
/// unless content is merged into the row (`MacWindowTitleBar.merge`) the system keeps drawing the
/// title (`apple.awt.windowTitleVisible`); gpui hides it for a transparent title bar.
pub fn show_native_title(window: &Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use objc2_app_kit::NSWindowTitleVisibility;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
        let view = handle.ns_view.as_ptr().cast::<AnyObject>();
        // SAFETY: the handle's view is the window's live content view, on the main thread.
        unsafe {
            let native: *mut AnyObject = msg_send![view, window];
            if let Some(native) = native.as_ref() {
                let _: () = msg_send![native, setTitleVisibility: NSWindowTitleVisibility::Visible];
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

impl Render for DialogWrapper {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let error = self.error.as_ref().and_then(|error| error(cx));
        let metrics = {
            let theme = cx.theme();
            crate::FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx)
        };
        let error_height = ERROR_TOP + metrics.height as f32 + ERROR_BOTTOM;
        // The dialog grows by the error's height while it shows one (`ErrorText`'s listener).
        if error.is_some() != self.error_shown {
            self.error_shown = error.is_some();
            let grown = if self.error_shown { px(error_height) } else { px(0.) };
            let size = size(self.size.width, self.size.height + grown);
            window.defer(cx, move |window, _| window.resize(size));
        }
        let theme = cx.theme();
        let background = theme.color_or("Panel.background", 0x191A1C);
        let font = crate::fonts::ui_font(&theme.ui_font_family);
        let size = theme.ui_font_size;
        let buttons: Vec<_> = self
            .buttons
            .iter()
            .enumerate()
            .flat_map(|(index, button)| {
                let gap = (index > 0).then(|| div().w(px(BUTTON_GAP)).flex_none().into_any_element());
                let element = Button::new(("dialog-button", index), button.label.clone())
                    .default_button(button.default)
                    .enabled(button.is_enabled(cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.close(DialogResult::Button(index), window, cx)))
                    .into_any_element();
                gap.into_iter().chain(std::iter::once(element))
            })
            .collect();
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::confirm))
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .font(font)
            .text_size(size)
            .child(title_bar(self.title.clone(), cx))
            .child(div().flex_1().min_h_0().px(px(INSET_X)).pt(px(INSET_Y)).child(self.content.clone()))
            .children(error.map(|error| {
                div()
                    .flex_none()
                    .h(px(error_height))
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .left(px(INSET_X + ERROR_SIDE))
                            .top(metrics.top_for_baseline(metrics.label_baseline(ERROR_TOP as i32, metrics.height)))
                            .line_height(metrics.line_height())
                            .whitespace_nowrap()
                            .text_color(theme.color_or("Label.errorForeground", 0xF0717A))
                            .child(error),
                    )
            }))
            // `SouthPanel`: the help button at the left (its 28 pixels centered in the buttons'
            // height), the actions at the right.
            .child(
                div()
                    .flex_none()
                    .flex()
                    .pt(px(SOUTH_TOP))
                    .pb(px(INSET_Y))
                    .px(px(INSET_X))
                    .children(self.help.then(|| div().pt(px((button::HEIGHT - HELP_WIDTH) / 2.)).child(HelpButton::new("dialog-help"))))
                    .child(div().flex_1())
                    .children(buttons),
            )
    }
}
