// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/searchEverywhere/frontend/src/ui/SePopupContentPane.kt
// - platform/searchEverywhere/frontend/src/ui/SePopupHeaderPane.kt
// - platform/searchEverywhere/frontend/src/ui/SeTextField.kt
// - platform/searchEverywhere/frontend/src/SeFrontendService.kt (the popup's position)
// - platform/platform-impl/src/com/intellij/ui/dsl/builder/components/TabbedPaneHeader.kt
// - platform/platform-impl/src/com/intellij/ui/searchComponents/ExtendableSearchTextField.kt
// - platform/lang-impl/src/com/intellij/ide/actions/searcheverywhere/HintHelper.kt
// - platform/util/ui/src/com/intellij/util/ui/JBUI.java (CurrentTheme.BigPopup)

//! Search Everywhere (`SePopupContentPane`): the tabs and their filter toolbar in the header, the
//! search field under it, and the results once there is something to search for.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use jolt_ui::ActionButton;
use jolt_ui::checkbox::CheckBox;
use jolt_ui::field_extensions::Extension;
use jolt_ui::search_field::SearchFieldWithExtension;
use jolt_ui::text_field::{TextField, TextFieldEvent};
use jolt_ui::text_metrics::java_string_width;
use jolt_ui::{ActiveTheme, FontMetrics};

/// `search.everywhere.new.minimum.width`.
const MIN_WIDTH: f32 = 700.;
/// `TabbedPane.tabHeight` (the Islands themes' 40), `BigPopup.tabInsets` (12 at each side),
/// `TabbedPane.tabContentMinWidth` (`IslandsUICustomization.calculateTabWidth`) and
/// `HeaderTabbedPaneUI.getTabLabelShiftY`.
const TAB_INSET: f32 = 12.;
const TAB_LABEL_SHIFT_Y: f32 = 1.;
/// `JBTabbedPane`'s tab label border (1 around).
const TAB_LABEL_BORDER: f32 = 1.;
/// `ExtendableSearchTextField.getPreferredSize`: at least 29 tall.
const FIELD_HEIGHT: f32 = 29.;
/// The search field's wrapper border (`JBUI.Borders.empty(3, 5)`).
const FIELD_WRAPPER_Y: f32 = 3.;
const FIELD_WRAPPER_X: f32 = 5.;
/// `CheckboxAction`'s check box: its empty right border.
const CHECKBOX_RIGHT: f32 = 9.;
/// `HintHelper`: the hint's insets, to line it up with the field's text.
const HINT_INSET: f32 = 3.;

/// A tab (`SeTab`): its id and name.
#[derive(Clone)]
pub(crate) struct Tab {
    pub id: &'static str,
    pub name: SharedString,
}

/// The tabs in their order (`SeTabsCustomizer`'s defaults with the providers IntelliJ has).
pub(crate) fn tabs() -> Vec<Tab> {
    [
        ("AllTab", "All"),
        ("ClassSearchEverywhereContributor", "Classes"),
        ("FileSearchEverywhereContributor", "Files"),
        ("SymbolSearchEverywhereContributor", "Symbols"),
        ("ActionSearchEverywhereContributor", "Actions"),
        ("TextSearchContributor", "Text"),
    ]
    .into_iter()
    .map(|(id, name)| Tab { id, name: name.into() })
    .collect()
}

pub(crate) struct SearchEverywhere {
    tabs: Vec<Tab>,
    selected: usize,
    field: Entity<TextField>,
    include_non_project: bool,
}

impl Focusable for SearchEverywhere {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl SearchEverywhere {
    pub fn new(tab: &str, cx: &mut Context<Self>) -> Self {
        let tabs = tabs();
        let selected = tabs.iter().position(|candidate| candidate.id == tab).unwrap_or(0);
        let field = cx.new(TextField::new);
        cx.subscribe(&field, |_, _, _: &TextFieldEvent, cx| cx.notify()).detach();
        Self { tabs, selected, field, include_non_project: false }
    }

    /// `HeaderTabbedPaneUI`: a tab's label width (the text in its border) and the tab's width,
    /// the label at least the content's least width (`IslandsUICustomization.calculateTabWidth`).
    fn tab_widths(&self, window: &Window, cx: &App) -> Vec<(f32, f32)> {
        let theme = cx.theme();
        let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
        let min_content = theme.int("TabbedPane.tabContentMinWidth", 24) as f32;
        self.tabs
            .iter()
            .map(|tab| {
                let label = f32::from(java_string_width(&tab.name, &font, theme.ui_font_size, window)) + 2. * TAB_LABEL_BORDER;
                (label, label.max(min_content) + 2. * TAB_INSET)
            })
            .collect()
    }

    /// The header's height (`SePopupHeaderPane`): the tabs' height in the header's insets
    /// (`SearchEverywhere.Header.insets`) and the line under it.
    fn header_height(cx: &App) -> f32 {
        let theme = cx.theme();
        let insets = theme.insets("SearchEverywhere.Header.insets", jolt_ui::Insets::new(2, 4, 0, 9));
        f32::from(insets.top) + theme.int("TabbedPane.tabHeight", 40) as f32 + f32::from(insets.bottom) + 1.
    }

    /// The search row's height: the field in `SearchFieldWithExtension`'s border and the wrapper's.
    fn field_row_height() -> f32 {
        FIELD_HEIGHT + 2. * (jolt_ui::search_field::CONTENT_INSET + jolt_ui::search_field::BORDER_INSET) + 2. * FIELD_WRAPPER_Y
    }

    /// `calcPreferredSize` in the compact mode: at least the least width, as tall as the header,
    /// the search field and the collapsed splitter's line.
    pub fn compact_size(cx: &App) -> gpui::Size<f32> {
        gpui::size(MIN_WIDTH, Self::header_height(cx) + Self::field_row_height() + 1.)
    }

    fn render_header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let insets = theme.insets("SearchEverywhere.Header.insets", jolt_ui::Insets::new(2, 4, 0, 9));
        let tab_height = theme.int("TabbedPane.tabHeight", 40) as f32;
        let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let label_height = metrics.height as f32 + 2. * TAB_LABEL_BORDER;
        let foreground = theme.color_or("Label.foreground", 0xD1D3D9);
        let mut x = f32::from(insets.left);
        let mut tabs = Vec::new();
        for (index, (tab, (label, width))) in self.tabs.iter().zip(self.tab_widths(window, cx)).enumerate() {
            let selected = index == self.selected;
            let group = SharedString::from(format!("se-tab-{index}"));
            // The label centered in the tab, its halves whole, shifted a pixel down.
            let label_x = ((width - label) / 2.).floor();
            let label_y = ((tab_height - label_height) / 2.).floor() + TAB_LABEL_SHIFT_Y;
            tabs.push(
                div()
                    .id(("se-tab", index))
                    .group(group.clone())
                    .absolute()
                    .left(px(x))
                    .top(insets.top)
                    .w(px(width))
                    .h(px(tab_height))
                    // `IslandsTabPainter`: the pill under the tab.
                    .child(jolt_ui::islands_tab::pill(px(tab_height), true, selected, group, theme))
                    .child(
                        div()
                            .absolute()
                            .left(px(label_x + TAB_LABEL_BORDER))
                            .top(px(label_y + TAB_LABEL_BORDER) + metrics.top_for_baseline(metrics.ascent))
                            .line_height(metrics.line_height())
                            .whitespace_nowrap()
                            .text_color(foreground)
                            .child(tab.name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = index;
                        cx.notify();
                    })),
            );
            x += width;
        }
        // The filter toolbar (`BigPopup.headerToolbarInsets`): the scope check box, then Preview,
        // the filter and Show in Find Tool Window, against the header's right inset.
        let toolbar = theme.insets("SearchEverywhere.Header.toolbarInsets", jolt_ui::Insets::new(2, 18, 2, 9));
        let checkbox_label = "Include non-project items";
        let checkbox_width = CheckBox::width(checkbox_label, window, cx) + CHECKBOX_RIGHT;
        let button = jolt_ui::action_toolbar::BUTTON_WIDTH;
        let button_height = jolt_ui::action_toolbar::BUTTON_HEIGHT;
        let toolbar_width = f32::from(toolbar.left) + checkbox_width + 3. * button + f32::from(toolbar.right);
        let toolbar_height = f32::from(toolbar.top) + button_height + f32::from(toolbar.bottom);
        let toolbar_x = MIN_WIDTH - f32::from(insets.right) - toolbar_width;
        let toolbar_y = f32::from(insets.top) + ((tab_height - toolbar_height) / 2.).floor();
        let this = cx.weak_entity();
        let header_height = Self::header_height(cx);
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(header_height))
            .bg(theme.color_chain(&["ComplexPopup.Header.background", "Popup.background"], 0x2B2D30))
            .border_b_1()
            // `CustomFrameDecorations.separatorForeground`: `JBUI.CurrentTheme.Separator.color`.
            .border_color(theme.color_or("Separator.separatorColor", 0x393B40))
            .children(tabs)
            .child(
                div()
                    .absolute()
                    .left(px(toolbar_x + f32::from(toolbar.left)))
                    .top(px(toolbar_y + f32::from(toolbar.top)))
                    .flex()
                    .h(px(button_height))
                    // The check box laid out in the button height from its top (its icon as tall).
                    .child(div().w(px(checkbox_width)).h(px(button_height)).child(
                        CheckBox::new("se-everywhere", checkbox_label, self.include_non_project).on_toggle(move |checked, _, cx| {
                            this.update(cx, |this, cx| {
                                this.include_non_project = checked;
                                cx.notify();
                            })
                            .ok();
                        }),
                    ))
                    .child(ActionButton::new("se-preview", "expui/general/previewHorizontally.svg"))
                    .child(ActionButton::new("se-filter", "expui/general/filter.svg"))
                    .child(ActionButton::new("se-find", "expui/general/openInToolWindow.svg")),
            )
    }

    fn render_field(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let background = theme.color_or("Popup.background", 0x2B2D30);
        // `HintHelper`: "Type / to see commands" as a text icon after the text, in
        // `BigPopup.searchFieldGrayForeground`, 3 in from its top and left.
        let hint = jolt_ui::text_icon::TextIcon::new(
            "Type / to see commands",
            theme.ui_font_size,
            theme.color_or("SearchEverywhere.SearchField.infoForeground", 0x868A91),
            gpui::transparent_black(),
        )
        .insets_sides(HINT_INSET, HINT_INSET, 0., 0.);
        let hint_size = hint.icon_size(window, cx);
        // `addHistoryExtensionToTextField`: the search icon with its history arrow before the text;
        // the hint, added last, is laid out first, at the right end.
        let extensions = vec![Extension::text(hint, hint_size), Extension::search(true)];
        div().flex_none().w_full().h(px(Self::field_row_height())).px(px(FIELD_WRAPPER_X)).py(px(FIELD_WRAPPER_Y)).bg(background).child(
            SearchFieldWithExtension::new("")
                .editor(self.field.clone())
                .background(background)
                .field_height(FIELD_HEIGHT)
                .extensions(extensions),
        )
    }
}

impl Render for SearchEverywhere {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header(window, cx);
        let field = self.render_field(window, cx);
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            // `AbstractPopup`'s Escape: the popup closes.
            .on_key_down(|event: &gpui::KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            })
            .bg(theme.color_or("Popup.background", 0x2B2D30))
            .font(jolt_ui::fonts::ui_font(&theme.ui_font_family))
            .text_size(theme.ui_font_size)
            .child(header)
            .child(field)
    }
}

/// Shows Search Everywhere on `tab` over `window` (`SeFrontendService.calcPositionAndShow`):
/// centered across the window, its middle a quarter of the way down.
pub(crate) fn show(tab: &str, window: &mut Window, cx: &mut App) {
    let content = cx.new(|cx| SearchEverywhere::new(tab, cx));
    let size = SearchEverywhere::compact_size(cx);
    let frame = window.bounds();
    let (frame_width, frame_height) = (f32::from(frame.size.width) as i32, f32::from(frame.size.height) as i32);
    let x = (frame_width - size.width as i32) / 2;
    let y = frame_height / 4 - size.height as i32 / 2;
    let origin = frame.origin + gpui::point(px(x as f32), px(y as f32));
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(origin, gpui::size(px(size.width), px(size.height))))),
        titlebar: None,
        focus: true,
        kind: gpui::WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let root = content.clone();
    cx.open_window(options, move |window, cx| {
        root.update(cx, |_, cx| {
            // `cancelOnClickOutside`: the popup closes when another window takes the focus.
            cx.observe_window_activation(window, |_, window, _| {
                if !window.is_window_active() {
                    window.remove_window();
                }
            })
            .detach();
        });
        let focus = root.focus_handle(cx);
        window.focus(&focus, cx);
        root
    })
    .detach();
}
