//! Icons: SVGs from `jolt-icons`, recolored for the active theme and rasterized at the
//! window's scale factor. gpui's own `svg()` element paints a single color, which would flatten
//! IntelliJ's multicolor icons, so icons are rendered to images instead.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, Global, Hsla, ImageSource, IntoElement, Pixels, RenderImage, RenderOnce, SharedString, Styled,
    Window, div, img, px,
};

use crate::{ActiveTheme, Theme};

/// Rendered icons by path, scale factor and theme generation.
#[derive(Default)]
struct IconCache {
    generation: u64,
    images: HashMap<(SharedString, u32), Option<Arc<RenderImage>>>,
}

impl Global for IconCache {}

fn render_icon(path: &SharedString, window: &Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    let scale = window.scale_factor();
    let theme: &Theme = cx.theme();
    let generation = theme.generation();
    let dark = theme.is_dark();
    let palette: Vec<_> = theme.icon_palette().to_vec();

    let cache = cx.default_global::<IconCache>();
    if cache.generation != generation {
        cache.generation = generation;
        cache.images.clear();
    }
    let key = (path.clone(), scale.to_bits());
    if let Some(image) = cache.images.get(&key) {
        return image.clone();
    }

    let image = jolt_icons::load(path, dark).and_then(|svg| {
        let svg = jolt_icons::patch_colors(&svg, &palette);
        cx.svg_renderer()
            .render_single_frame(&svg, scale)
            .map_err(|error| log::warn!("cannot render icon {path}: {error}"))
            .ok()
    });
    if image.is_none() {
        log::warn!("missing icon {path}");
    }
    cx.default_global::<IconCache>().images.insert(key, image.clone());
    image
}

/// An icon from `jolt-icons`, 16px unless sized otherwise.
#[derive(IntoElement)]
pub struct Icon {
    path: SharedString,
    size: Pixels,
    tint: Option<Hsla>,
}

pub fn icon(path: impl Into<SharedString>) -> Icon {
    Icon { path: path.into(), size: px(16.), tint: None }
}

impl Icon {
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Paints the icon's shape in one color, as IntelliJ does for icons on a selected
    /// background (for example a selected tool window button).
    pub fn tint(mut self, color: Hsla) -> Self {
        self.tint = Some(color);
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(color) = self.tint {
            // gpui's svg() paints the shape as a mask in the text color.
            let dark = cx.theme().is_dark();
            return match jolt_icons::load(&self.path, dark) {
                Some(data) => gpui::svg()
                    .data(&data)
                    .size(self.size)
                    .flex_none()
                    .text_color(color)
                    .into_any_element(),
                None => div().size(self.size).flex_none().into_any_element(),
            };
        }
        match render_icon(&self.path, window, cx) {
            Some(image) => img(ImageSource::Render(image)).size(self.size).flex_none().into_any_element(),
            None => div().size(self.size).flex_none().into_any_element(),
        }
    }
}
