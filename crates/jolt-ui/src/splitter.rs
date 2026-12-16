// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/util/ui/src/com/intellij/openapi/ui/Splitter.java (doLayout, computeFirstComponentSize)
// - platform/platform-api/src/com/intellij/ui/OnePixelSplitter.java

//! `OnePixelSplitter`: two components side by side (or one over the other) with a one pixel
//! divider between them, the first taking `proportion` of the room. Each keeps its minimum size
//! while there is room for both; with less, they share it in the ratio of their minimum sizes
//! (`LackOfSpaceStrategy.SIMPLE_RATIO`).

use gpui::{AnyElement, App, Bounds, ElementId, Hsla, IntoElement, ParentElement as _, Pixels, RenderOnce, Styled, Window, canvas, div, prelude::*, px};

use crate::ActiveTheme as _;

/// `OnePixelSplitter`'s divider width.
const DIVIDER_WIDTH: f32 = 1.;

#[derive(IntoElement)]
pub struct Splitter {
    id: ElementId,
    vertical: bool,
    proportion: f32,
    first: AnyElement,
    second: AnyElement,
    first_minimum: f32,
    second_minimum: f32,
}

impl Splitter {
    /// A splitter laying `first` and `second` out side by side, or one over the other when
    /// `vertical`, the first taking `proportion` of the room.
    pub fn new(id: impl Into<ElementId>, vertical: bool, proportion: f32, first: impl IntoElement, second: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            vertical,
            proportion,
            first: first.into_any_element(),
            second: second.into_any_element(),
            first_minimum: 0.,
            second_minimum: 0.,
        }
    }

    /// The components' minimum sizes along the split, which the splitter honors
    /// (`isHonorMinimumSize`).
    pub fn minimum_sizes(mut self, first: f32, second: f32) -> Self {
        self.first_minimum = first;
        self.second_minimum = second;
        self
    }
}

/// `Splitter.computeFirstComponentSize`, without preferred sizes (`myHonorPreferredSize` is off by
/// default): the first component's size in `total`, the room less the divider.
pub fn first_component_size(total: f32, proportion: f32, first_minimum: f32, second_minimum: f32) -> f32 {
    let mut size1 = proportion * total;
    let size2 = total - size1;
    if total < first_minimum + second_minimum {
        size1 = first_minimum / (first_minimum + second_minimum) * total;
    } else if size1 < first_minimum {
        size1 = first_minimum;
    } else if size2 < second_minimum {
        size1 = total - second_minimum;
    }
    size1
}

/// `Splitter.doLayout`: the first component's and the divider's whole-pixel sizes in `total`.
pub fn layout(total: f32, proportion: f32, first_minimum: f32, second_minimum: f32) -> (f32, f32) {
    let total = total.floor();
    if total <= 0. {
        return (0., 0.);
    }
    if total <= DIVIDER_WIDTH {
        return (0., total);
    }
    let size1 = first_component_size(total - DIVIDER_WIDTH, proportion, first_minimum, second_minimum);
    // `(int) Math.round`: halves up.
    ((size1 + 0.5).floor().max(0.), DIVIDER_WIDTH)
}

impl RenderOnce for Splitter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| None::<Bounds<Pixels>>);
        let bounds = *state.read(cx);
        let divider: Hsla = cx.theme().color_or("OnePixelDivider.background", 0x26282C);
        let vertical = self.vertical;
        let total = bounds.map(|bounds| f32::from(if vertical { bounds.size.height } else { bounds.size.width }));
        let (first_size, divider_size) = match total {
            Some(total) => layout(total, self.proportion, self.first_minimum, self.second_minimum),
            None => (0., DIVIDER_WIDTH),
        };
        let measured = state.clone();
        let container = div().relative().size_full().flex();
        let container = if vertical { container.flex_col() } else { container };
        let first = div().flex_none().overflow_hidden().child(self.first);
        let first = if vertical { first.w_full().h(px(first_size)) } else { first.h_full().w(px(first_size)) };
        let line = div().flex_none().bg(divider);
        let line = if vertical { line.w_full().h(px(divider_size)) } else { line.h_full().w(px(divider_size)) };
        let second = div().flex_1().overflow_hidden().child(self.second);
        let second = if vertical { second.w_full().min_h_0() } else { second.h_full().min_w_0() };
        container
            // Until the first layout gives the splitter its size, show nothing of the first part.
            .when(total.is_some(), |d| d.child(first).child(line))
            .child(second)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        measured.update(cx, |state, _| {
                            if state.map(|old| old.size) != Some(bounds.size) {
                                *state = Some(bounds);
                                window.refresh();
                            }
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_as_splitter_does() {
        // The log's branches splitter at 1280: 0.3 of the 1279 left by the divider.
        assert_eq!(layout(1280., 0.3, 0., 0.), (384., 1.));
        // Its details splitter at 895: 0.7 of 894.
        assert_eq!(layout(895., 0.7, 0., 0.), (626., 1.));
        // Minimum sizes: the first keeps its own, or the second its own...
        assert_eq!(layout(101., 0.1, 30., 20.), (30., 1.));
        assert_eq!(layout(101., 0.9, 30., 20.), (80., 1.));
        // ...and with too little room for both they share it by their ratio.
        assert_eq!(layout(41., 0.5, 30., 10.), (30., 1.));
    }
}
