// Copyright 2000-2024 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/options/ex/GlassPanel.java
// - platform/platform-impl/src/com/intellij/openapi/options/newEditor/SpotlightPainter.kt

//! The settings search's spotlight (`SpotlightPainter`): while the tree or the search field has
//! the focus, the page dims but for the options that answer the filter, each in a rounded hole
//! outlined in orange.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Global, Hsla, IntoElement, Pixels, SharedString, Styled, Window, canvas, point, px,
};

use jolt_ui::ActiveTheme as _;

use crate::form::Padding;

/// The filter to light options for, and the holes the lit options leave in the overlay, in window
/// coordinates, gathered as they prepaint.
#[derive(Clone, Default)]
pub struct Spotlight {
    pub filter: String,
    pub holes: Rc<RefCell<Vec<Bounds<Pixels>>>>,
}

impl Global for Spotlight {}

/// `GlassPanel.getComponentHInset`/`getComponentVInset` plus the offset of 1: how far a hole
/// reaches past its component.
const H_INSET: f32 = 8.;
const V_INSET: f32 = 6.;
/// The outline's width.
const STROKE: f32 = 2.;

/// A component's hole, if one of its texts answers the filter: an empty element over the
/// component's bounds widened by the insets and narrowed by its own `insets`
/// (`GlassPanel.getComponentArea`), which records its place as it prepaints. Placed absolutely
/// by the caller, at the returned position and size relative to the component's parent.
pub fn hole(texts: &[SharedString], bounds: Bounds<f32>, insets: Padding, cx: &App) -> Option<(AnyElement, Bounds<f32>)> {
    let spotlight = cx.try_global::<Spotlight>()?;
    if spotlight.filter.is_empty() || !texts.iter().any(|text| crate::search::is_highlighted(text, &spotlight.filter)) {
        return None;
    }
    let area = Bounds {
        origin: gpui::point(bounds.origin.x - H_INSET + insets.left, bounds.origin.y - V_INSET + insets.top),
        size: gpui::size(
            bounds.size.width + 2. * H_INSET - insets.left - insets.right,
            bounds.size.height + 2. * V_INSET - insets.top - insets.bottom,
        ),
    };
    let holes = spotlight.holes.clone();
    let element = canvas(move |bounds, _, _| holes.borrow_mut().push(bounds), |_, _, _, _| {}).size_full().into_any_element();
    Some((element, area))
}

/// The spotlight's colors: `Settings.Spotlight.backgroundColor`, else the page's background made
/// darker at an alpha of 100; `Settings.Spotlight.borderColor`, else the palette's orange. The
/// keys are looked up as `UIManager.getColor` does, so the theme's `*.borderColor` rule does not
/// apply.
pub fn colors(background: Hsla, cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    let overlay = theme.exact_color("Settings.Spotlight.backgroundColor").unwrap_or_else(|| {
        // `Color.darker`: each channel times 0.7, truncated.
        let rgba = gpui::Rgba::from(background);
        let darker = |channel: f32| ((channel * 255.).round() * 0.7).floor() / 255.;
        Hsla::from(gpui::Rgba { r: darker(rgba.r), g: darker(rgba.g), b: darker(rgba.b), a: 100. / 255. })
    });
    let border = theme.exact_color("Settings.Spotlight.borderColor").unwrap_or_else(|| {
        if theme.is_dark() {
            theme.color_or("ColorPalette.Orange4", 0xA36B4E)
        } else {
            theme.color_or("ColorPalette.Orange6", 0xE08855)
        }
    });
    (overlay, border)
}

/// `GlassPanel.paintSpotlight`: the overlay over `surface` but for the holes, and the holes'
/// outlines, the 2 pixel stroke normalized half a pixel in.
pub fn paint(surface: Bounds<Pixels>, holes: &[Bounds<Pixels>], overlay: Hsla, border: Hsla, window: &mut Window) {
    if holes.is_empty() {
        return;
    }
    window.with_content_mask(Some(ContentMask { bounds: surface }), |window| {
        let mut fill = gpui::PathBuilder::fill();
        let outer = surface.dilate(px(STROKE));
        fill.move_to(outer.origin);
        fill.line_to(outer.top_right());
        fill.line_to(outer.bottom_right());
        fill.line_to(outer.bottom_left());
        fill.close();
        for hole in holes {
            rounded_rect(&mut fill, *hole, 0.);
        }
        if let Ok(path) = fill.build() {
            window.paint_path(path, overlay);
        }
        for hole in holes {
            let mut stroke = gpui::PathBuilder::stroke(px(STROKE));
            rounded_rect(&mut stroke, *hole, 0.5);
            if let Ok(path) = stroke.build() {
                window.paint_path(path, border);
            }
        }
    });
}

/// A `RoundRectangle2D` with arcs of the height, at most 30, moved `shift` right and down.
fn rounded_rect(path: &mut gpui::PathBuilder, hole: Bounds<Pixels>, shift: f32) {
    let x = f32::from(hole.origin.x) + shift;
    let y = f32::from(hole.origin.y) + shift;
    let (w, h) = (f32::from(hole.size.width), f32::from(hole.size.height));
    let r = (h.min(30.) / 2.).min(w / 2.);
    let p = |x: f32, y: f32| point(px(x), px(y));
    let radii = p(r, r);
    path.move_to(p(x + r, y));
    path.line_to(p(x + w - r, y));
    path.arc_to(radii, px(0.), false, true, p(x + w, y + r));
    path.line_to(p(x + w, y + h - r));
    path.arc_to(radii, px(0.), false, true, p(x + w - r, y + h));
    path.line_to(p(x + r, y + h));
    path.arc_to(radii, px(0.), false, true, p(x, y + h - r));
    path.line_to(p(x, y + r));
    path.arc_to(radii, px(0.), false, true, p(x + r, y));
    path.close();
}
