//! The Kotlin UI DSL form layout (`jolt_ui::form_layout`), with the Settings dialog's search
//! spotlight over the cells that match.

pub use jolt_ui::form_layout::*;

use gpui::{AnyElement, App, Window};

pub fn layout(rows: Vec<Row>, fill: Option<f32>, window: &Window, cx: &App) -> (AnyElement, f32, f32) {
    jolt_ui::form_layout::layout_with(rows, fill, Some(&crate::spotlight::hole), window, cx)
}
