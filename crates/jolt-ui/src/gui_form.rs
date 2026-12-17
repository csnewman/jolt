//! Drawing a GUI Designer form laid out by [`crate::grid_layout_manager`]: its components'
//! sizes as Swing gives them, and each element placed at the bounds the layout gives it.

use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

use crate::grid_layout_manager::{GridConstraints as C, Item, Layout, Rectangle};
use crate::text_metrics::java_string_width;
use crate::{ActiveTheme, FontMetrics, Size};

/// A `JLabel`'s size: its text's width and the font's height.
pub fn label_size(text: &str, window: &Window, cx: &App) -> Size {
    let theme = cx.theme();
    let font = crate::fonts::ui_font(&theme.ui_font_family);
    let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
    Size::new(f32::from(java_string_width(text, &font, theme.ui_font_size, window)) as i32, metrics.height)
}

/// A form's label in the first column: its own size, fixed, at `anchor`.
pub fn label_item(row: usize, anchor: i32, text: &str, window: &Window, cx: &App) -> Item {
    let size = label_size(text, window, cx);
    Item::new(C::new(row, 0, 1, 1, anchor, C::FILL_NONE, C::SIZEPOLICY_FIXED, C::SIZEPOLICY_FIXED), size, size)
}

/// An item's bounds in the layout, `None` for one not placed.
pub fn bounds(layout: &Layout, index: usize) -> Option<Rectangle> {
    layout.bounds.get(index).copied().flatten()
}

/// The bounds of an item of a nested grid, in the form: the nested panel's bounds offset by the
/// item's in the panel.
pub fn nested_bounds(layout: &Layout, panel: usize, index: usize) -> Option<Rectangle> {
    let origin = bounds(layout, panel)?;
    let inner = layout.nested.get(panel)?.as_ref()?.bounds.get(index).copied().flatten()?;
    Some(Rectangle { x: inner.x + origin.x, y: inner.y + origin.y, ..inner })
}

/// An element at a layout's bounds.
pub fn place(bounds: Option<Rectangle>, element: impl IntoElement) -> Option<AnyElement> {
    let bounds = bounds?;
    Some(
        div()
            .absolute()
            .left(px(bounds.x as f32))
            .top(px(bounds.y as f32))
            .w(px(bounds.width as f32))
            .h(px(bounds.height as f32))
            .child(element)
            .into_any_element(),
    )
}

/// A `JLabel`'s text at its bounds, centered in them as Swing lays a label out.
pub fn label(text: impl Into<SharedString>, bounds: Option<Rectangle>, cx: &App) -> Option<AnyElement> {
    let theme = cx.theme();
    let metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, gpui::FontWeight::NORMAL, cx);
    let height = bounds.map_or(0, |bounds| bounds.height);
    place(
        bounds,
        div().relative().size_full().child(
            div()
                .absolute()
                .left_0()
                .top(metrics.top_for_baseline(metrics.label_baseline(0, height)))
                .line_height(metrics.line_height())
                .whitespace_nowrap()
                .text_color(theme.color_or("Label.foreground", 0xD1D3D9))
                .child(text.into()),
        ),
    )
}
