// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/forms_rt/src/com/intellij/uiDesigner/core/GridLayoutManager.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/AbstractLayout.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/DimensionInfo.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/HorizontalInfo.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/VerticalInfo.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/LayoutState.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/Util.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/GridConstraints.java
// - platform/forms_rt/src/com/intellij/uiDesigner/core/Spacer.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout2Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout3Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout4Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout5Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout6Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout7Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/Layout8Test.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/GapsTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/SpansTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/IndentTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/PrefSizeTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/EliminateTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/EmptyPanelTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/EqualSizeCellsTest.java
// - java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core/TextAreasTest.java

//! The GUI Designer's layout, `GridLayoutManager` (`platform/forms_rt`), kept for the dialogs IntelliJ
//! still builds as `.form` files (see "Dialogs on older layout managers" in `docs/fork-candidates.md`).
//!
//! Items sit in a grid of rows and columns, in the cells their [`GridConstraints`] name. A cell takes
//! the size of the items only in it, and an item over several cells widens them as the cells' size
//! policies decide. Columns are `h_gap` apart and rows `v_gap`, but only where an item ends in one
//! cell and another starts in the next cell that is not empty. Room beyond the preferred size goes
//! to the cells that want to grow, else to those that can, else to those that items start in, else
//! to all; below the preferred size, the room beyond the minimum goes first to the cells below
//! their preferred size.
//!
//! This is the layout's arithmetic alone, in Swing's integer pixels. A component is its minimum and
//! preferred sizes and its visibility (a [`Component`]); the container is its insets and size. A
//! component's own maximum size plays no part: `Util.getMaximumSize` reads only the constraints'.
//! Nested panels with a `GridLayoutManager` of their own ([`Component::Grid`]) are sized by it and
//! can take the outer grid's cells over (`useParentLayout`).
//!
//! Not ported: the designer's extra insets (`DESIGN_TIME_INSETS`) and grid lines, and the row and
//! column stretches, which `DimensionInfo` leaves at 1 whatever the layout's are. Neither is the
//! `useParentLayout` case of a grid panel wrapped alone in a panel with another layout manager:
//! sizing it needs that other layout.

use crate::{Insets, Size};

/// `AbstractLayout.DEFAULT_HGAP`: the gap between columns when no grid up the hierarchy sets one.
pub const DEFAULT_HGAP: i32 = 10;
/// `AbstractLayout.DEFAULT_VGAP`: the gap between rows when no grid up the hierarchy sets one.
pub const DEFAULT_VGAP: i32 = 5;
/// `Util.DEFAULT_INDENT`: one step of [`GridConstraints::indent`].
pub const DEFAULT_INDENT: i32 = 10;

/// `GridLayoutManager.myMinCellSize` as the designer's constructor leaves it. The constructor of
/// generated code, which takes the margin and gaps, sets it to 0.
const DESIGN_MIN_CELL_SIZE: i32 = 20;

/// `GridConstraints`: the cells an item takes and how it sits in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridConstraints {
    pub row: usize,
    pub column: usize,
    pub row_span: usize,
    pub col_span: usize,
    /// [`Self::ANCHOR_CENTER`] or `ANCHOR_*` flags.
    pub anchor: i32,
    /// `FILL_*`.
    pub fill: i32,
    /// `SIZEPOLICY_*` flags, across.
    pub h_size_policy: i32,
    /// `SIZEPOLICY_*` flags, down.
    pub v_size_policy: i32,
    /// Overrides the component's minimum size in each dimension that is not negative.
    pub minimum_size: Size,
    /// Overrides the component's preferred size in each dimension that is not negative.
    pub preferred_size: Size,
    /// The item's maximum size, unbounded in a negative dimension: the only one the layout reads.
    pub maximum_size: Size,
    /// The offset from the cell's left, in steps of [`DEFAULT_INDENT`].
    pub indent: i32,
    /// A nested grid panel takes the cells of this grid that it spans when it has as many.
    pub use_parent_layout: bool,
}

impl GridConstraints {
    pub const FILL_NONE: i32 = 0;
    pub const FILL_HORIZONTAL: i32 = 1;
    pub const FILL_VERTICAL: i32 = 2;
    pub const FILL_BOTH: i32 = Self::FILL_HORIZONTAL | Self::FILL_VERTICAL;

    pub const ANCHOR_CENTER: i32 = 0;
    pub const ANCHOR_NORTH: i32 = 1;
    pub const ANCHOR_SOUTH: i32 = 2;
    pub const ANCHOR_EAST: i32 = 4;
    pub const ANCHOR_WEST: i32 = 8;
    pub const ANCHOR_NORTHEAST: i32 = Self::ANCHOR_NORTH | Self::ANCHOR_EAST;
    pub const ANCHOR_SOUTHEAST: i32 = Self::ANCHOR_SOUTH | Self::ANCHOR_EAST;
    pub const ANCHOR_SOUTHWEST: i32 = Self::ANCHOR_SOUTH | Self::ANCHOR_WEST;
    pub const ANCHOR_NORTHWEST: i32 = Self::ANCHOR_NORTH | Self::ANCHOR_WEST;

    pub const SIZEPOLICY_FIXED: i32 = 0;
    pub const SIZEPOLICY_CAN_SHRINK: i32 = 1;
    pub const SIZEPOLICY_CAN_GROW: i32 = 2;
    pub const SIZEPOLICY_WANT_GROW: i32 = 4;

    /// No size: the `Dimension(-1, -1)` a `null` size becomes.
    pub const UNSET: Size = Size::new(-1, -1);

    /// `GridConstraints(row, column, rowSpan, colSpan, anchor, fill, HSizePolicy, VSizePolicy, null,
    /// null, null)`, in the order of a `.form` file's `<grid>` attributes.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        row: usize,
        column: usize,
        row_span: usize,
        col_span: usize,
        anchor: i32,
        fill: i32,
        h_size_policy: i32,
        v_size_policy: i32,
    ) -> Self {
        Self {
            row,
            column,
            row_span,
            col_span,
            anchor,
            fill,
            h_size_policy,
            v_size_policy,
            minimum_size: Self::UNSET,
            preferred_size: Self::UNSET,
            maximum_size: Self::UNSET,
            indent: 0,
            use_parent_layout: false,
        }
    }

    pub fn with_minimum_size(mut self, size: Size) -> Self {
        self.minimum_size = size;
        self
    }

    pub fn with_preferred_size(mut self, size: Size) -> Self {
        self.preferred_size = size;
        self
    }

    pub fn with_maximum_size(mut self, size: Size) -> Self {
        self.maximum_size = size;
        self
    }

    pub fn with_indent(mut self, indent: i32) -> Self {
        self.indent = indent;
        self
    }

    pub fn with_use_parent_layout(mut self, use_parent_layout: bool) -> Self {
        self.use_parent_layout = use_parent_layout;
        self
    }
}

impl Default for GridConstraints {
    /// `GridConstraints()`: cell (0, 0), centred, not filled, able to shrink and grow both ways.
    fn default() -> Self {
        let policy = Self::SIZEPOLICY_CAN_GROW | Self::SIZEPOLICY_CAN_SHRINK;
        Self::new(0, 0, 1, 1, Self::ANCHOR_CENTER, Self::FILL_NONE, policy, policy)
    }
}

/// What the layout reads of a component.
#[derive(Clone, Debug)]
pub enum Component {
    /// A component with its `getMinimumSize` and `getPreferredSize`.
    Sized { minimum: Size, preferred: Size },
    /// `Spacer`: sized 0, it takes room only by its size policies, and a cell that only spacers start
    /// in counts as empty.
    Spacer,
    /// A panel laid out by a `GridLayoutManager` of its own, which gives its minimum and preferred
    /// sizes (`minimumLayoutSize`, `preferredLayoutSize`).
    Grid(GridPanel),
}

/// A component added to the grid with its constraints.
#[derive(Clone, Debug)]
pub struct Item {
    pub constraints: GridConstraints,
    pub component: Component,
    /// `isVisible()`: the layout leaves invisible components out (`LayoutState`).
    pub visible: bool,
}

impl Item {
    pub fn new(constraints: GridConstraints, minimum: Size, preferred: Size) -> Self {
        Self { constraints, component: Component::Sized { minimum, preferred }, visible: true }
    }

    pub fn spacer(constraints: GridConstraints) -> Self {
        Self { constraints, component: Component::Spacer, visible: true }
    }

    pub fn grid(constraints: GridConstraints, panel: GridPanel) -> Self {
        Self { constraints, component: Component::Grid(panel), visible: true }
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

/// A panel laid out by a `GridLayoutManager`, nested in another grid.
#[derive(Clone, Debug)]
pub struct GridPanel {
    pub layout: GridLayoutManager,
    /// `getInsets()`: its border's insets.
    pub insets: Insets,
    pub items: Vec<Item>,
}

/// `java.awt.Rectangle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// What `layoutContainer` sets: the cells' bounds and each item's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// `getXs`, `getWidths`: each column's left and width in the container.
    pub xs: Vec<i32>,
    pub widths: Vec<i32>,
    /// `getYs`, `getHeights`: each row's top and height in the container.
    pub ys: Vec<i32>,
    pub heights: Vec<i32>,
    /// Each item's bounds in the container, in the order of the items. `None` for an invisible
    /// item, which the layout does not place.
    pub bounds: Vec<Option<Rectangle>>,
    /// For each visible [`Component::Grid`] item, its own layout, in its coordinates.
    pub nested: Vec<Option<Layout>>,
}

/// `GridLayoutManager`: the grid's size and spacing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridLayoutManager {
    pub row_count: usize,
    pub column_count: usize,
    /// `myMargin`: room between the container's insets and the cells.
    pub margin: Insets,
    /// `myHGap`: the gap between columns, or -1 to take the closest grid's up the hierarchy
    /// ([`DEFAULT_HGAP`] without one).
    pub h_gap: i32,
    /// `myVGap`: the gap between rows, or -1 to take the closest grid's up the hierarchy
    /// ([`DEFAULT_VGAP`] without one).
    pub v_gap: i32,
    /// `mySameSizeHorizontally`: all columns as wide as the widest.
    pub same_size_horizontally: bool,
    /// `mySameSizeVertically`: all rows as tall as the tallest.
    pub same_size_vertically: bool,
    /// `myMinCellSize`: the smallest size of a row or column, empty ones included.
    pub min_cell_size: i32,
}

impl GridLayoutManager {
    /// `GridLayoutManager(rowCount, columnCount)`, the designer's: gaps inherited, cells at least
    /// 20 pixels.
    pub fn new(row_count: usize, column_count: usize) -> Self {
        assert!(column_count >= 1, "wrong columnCount: {column_count}");
        assert!(row_count >= 1, "wrong rowCount: {row_count}");
        Self {
            row_count,
            column_count,
            margin: Insets::default(),
            h_gap: -1,
            v_gap: -1,
            same_size_horizontally: false,
            same_size_vertically: false,
            min_cell_size: DESIGN_MIN_CELL_SIZE,
        }
    }

    /// `GridLayoutManager(rowCount, columnCount, margin, hGap, vGap)`, which generated code calls:
    /// cells may be as small as their items.
    pub fn with_margin_and_gaps(row_count: usize, column_count: usize, margin: Insets, h_gap: i32, v_gap: i32) -> Self {
        // `setHGap`, `setVGap`.
        assert!(h_gap >= -1, "wrong hGap: {h_gap}");
        assert!(v_gap >= -1, "wrong vGap: {v_gap}");
        Self { margin, h_gap, v_gap, min_cell_size: 0, ..Self::new(row_count, column_count) }
    }

    /// The `sameSizeHorizontally` and `sameSizeVertically` of the constructor that takes them.
    pub fn with_same_sizes(mut self, horizontally: bool, vertically: bool) -> Self {
        self.same_size_horizontally = horizontally;
        self.same_size_vertically = vertically;
        self
    }

    /// `minimumLayoutSize`: the container's minimum size, with `insets` its own insets.
    pub fn minimum_size(&self, items: &[Item], insets: Insets) -> Size {
        let (horizontal, vertical) = self.validate_infos(items, insets);
        Size::new(horizontal.minimum_layout_size(), vertical.minimum_layout_size())
    }

    /// `preferredLayoutSize`: the container's preferred size, with `insets` its own insets.
    pub fn preferred_size(&self, items: &[Item], insets: Insets) -> Size {
        let (horizontal, vertical) = self.validate_infos(items, insets);
        Size::new(horizontal.preferred_layout_size(), vertical.preferred_layout_size())
    }

    /// `maximumLayoutSize`: unbounded.
    pub fn maximum_size(&self) -> Size {
        Size::new(i32::MAX, i32::MAX)
    }

    /// `layoutContainer`: places the items in a container of `size` with `insets` its own insets, and
    /// the items of nested grid panels in them.
    pub fn layout(&self, items: &[Item], insets: Insets, size: Size) -> Layout {
        let (horizontal, vertical) = self.validate_infos(items, insets);
        combine(items, horizontal.layout_container(size.width, None), vertical.layout_container(size.height, None))
    }

    /// `validateInfos` for a grid no other grid contains: `HorizontalInfo` and `VerticalInfo` with
    /// the gaps `getHGapImpl` and `getVGapImpl` resolve.
    fn validate_infos<'a>(&'a self, items: &'a [Item], insets: Insets) -> (GridAxis<'a>, GridAxis<'a>) {
        (
            GridAxis::new(self, insets, items, Axis::Horizontal, DEFAULT_HGAP),
            GridAxis::new(self, insets, items, Axis::Vertical, DEFAULT_VGAP),
        )
    }
}

/// The direction `HorizontalInfo` or `VerticalInfo` covers. The layout works on each on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    fn length(self, size: Size) -> i32 {
        match self {
            Axis::Horizontal => size.width,
            Axis::Vertical => size.height,
        }
    }

    /// `getOriginalCell`.
    fn cell(self, constraints: &GridConstraints) -> usize {
        match self {
            Axis::Horizontal => constraints.column,
            Axis::Vertical => constraints.row,
        }
    }

    /// `getOriginalSpan`.
    fn span(self, constraints: &GridConstraints) -> usize {
        match self {
            Axis::Horizontal => constraints.col_span,
            Axis::Vertical => constraints.row_span,
        }
    }

    /// `getSizePolicy`.
    fn size_policy(self, constraints: &GridConstraints) -> i32 {
        match self {
            Axis::Horizontal => constraints.h_size_policy,
            Axis::Vertical => constraints.v_size_policy,
        }
    }

    /// `getCellCount`, `getChildLayoutCellCount`.
    fn cell_count(self, layout: &GridLayoutManager) -> usize {
        match self {
            Axis::Horizontal => layout.column_count,
            Axis::Vertical => layout.row_count,
        }
    }

    /// `getHGap`, `getVGap`.
    fn gap(self, layout: &GridLayoutManager) -> i32 {
        match self {
            Axis::Horizontal => layout.h_gap,
            Axis::Vertical => layout.v_gap,
        }
    }

    fn same_size(self, layout: &GridLayoutManager) -> bool {
        match self {
            Axis::Horizontal => layout.same_size_horizontally,
            Axis::Vertical => layout.same_size_vertically,
        }
    }

    /// The left or top inset.
    fn leading(self, insets: Insets) -> i32 {
        match self {
            Axis::Horizontal => insets.left,
            Axis::Vertical => insets.top,
        }
    }

    /// The right or bottom inset.
    fn trailing(self, insets: Insets) -> i32 {
        match self {
            Axis::Horizontal => insets.right,
            Axis::Vertical => insets.bottom,
        }
    }

    fn fill(self) -> i32 {
        match self {
            Axis::Horizontal => GridConstraints::FILL_HORIZONTAL,
            Axis::Vertical => GridConstraints::FILL_VERTICAL,
        }
    }

    /// The anchor flag towards the left or top.
    fn anchor_leading(self) -> i32 {
        match self {
            Axis::Horizontal => GridConstraints::ANCHOR_WEST,
            Axis::Vertical => GridConstraints::ANCHOR_NORTH,
        }
    }

    /// The anchor flag towards the right or bottom.
    fn anchor_trailing(self) -> i32 {
        match self {
            Axis::Horizontal => GridConstraints::ANCHOR_EAST,
            Axis::Vertical => GridConstraints::ANCHOR_SOUTH,
        }
    }

    /// The indent `Util` adds to a width (`addIndent`); heights take none.
    fn indent(self, constraints: &GridConstraints) -> i32 {
        match self {
            Axis::Horizontal => DEFAULT_INDENT * constraints.indent,
            Axis::Vertical => 0,
        }
    }

    fn name(self) -> (&'static str, &'static str) {
        match self {
            Axis::Horizontal => ("column", "col span"),
            Axis::Vertical => ("row", "row span"),
        }
    }
}

/// `Util.getSize`: the overridden size where it is not negative, else the component's own.
fn get_size(overridden: i32, own: i32) -> i32 {
    if overridden >= 0 { overridden } else { own }
}

/// A visible component along one axis: what `DimensionInfo` reads of it and its constraints.
struct ComponentInfo<'a> {
    constraints: &'a GridConstraints,
    /// `getCell`, `getSpan`: the constraints' cell and span.
    cell: usize,
    span: usize,
    /// `getSizePolicy`.
    size_policy: i32,
    /// `getMinimumWidth`: `Util.getMinimumSize` with the indent.
    minimum: i32,
    /// `getPreferredWidth`: `Util.getPreferredSize` with the indent.
    preferred: i32,
    /// `Util.getMinimumSize` without the indent, and `Util.getMaximumSize`: the bounds
    /// `Util.adjustSize` keeps the component in.
    adjust_minimum: i32,
    adjust_maximum: i32,
    /// `instanceof Spacer`.
    spacer: bool,
    /// The axis of the panel's own grid, for a [`Component::Grid`].
    grid: Option<Box<GridAxis<'a>>>,
}

impl<'a> ComponentInfo<'a> {
    fn new(item: &'a Item, axis: Axis, gap: i32) -> Self {
        let constraints = &item.constraints;
        let (own_minimum, own_preferred, spacer, grid) = match &item.component {
            Component::Sized { minimum, preferred } => (axis.length(*minimum), axis.length(*preferred), false, None),
            // `Spacer.getMinimumSize`, `getPreferredSize`.
            Component::Spacer => (0, 0, true, None),
            // `JPanel.getMinimumSize` and `getPreferredSize` ask the panel's layout. Its gap, when it
            // sets none, is this grid's (`getHGapImpl` walks up the hierarchy).
            Component::Grid(panel) => {
                let grid = GridAxis::new(&panel.layout, panel.insets, &panel.items, axis, gap);
                (grid.minimum_layout_size(), grid.preferred_layout_size(), false, Some(Box::new(grid)))
            }
        };
        let adjust_minimum = get_size(axis.length(constraints.minimum_size), own_minimum);
        Self {
            constraints,
            cell: axis.cell(constraints),
            span: axis.span(constraints),
            size_policy: axis.size_policy(constraints),
            minimum: adjust_minimum + axis.indent(constraints),
            preferred: get_size(axis.length(constraints.preferred_size), own_preferred) + axis.indent(constraints),
            adjust_minimum,
            adjust_maximum: get_size(axis.length(constraints.maximum_size), i32::MAX),
            spacer,
            grid,
        }
    }

    /// `componentBelongsCell`.
    fn belongs_cell(&self, cell_index: usize) -> bool {
        self.cell <= cell_index && cell_index < self.cell + self.span
    }
}

/// `DimensionInfo` (`HorizontalInfo`, `VerticalInfo`): the visible components along one axis and
/// the size policy of each cell.
struct DimensionInfo<'a> {
    cell_count: usize,
    gap: i32,
    /// `LayoutState`'s components: the visible items, in their order.
    components: Vec<ComponentInfo<'a>>,
    /// `myStretches`: all 1.
    stretches: Vec<i32>,
    spans_after_elimination: Vec<usize>,
    cell_size_policies: Vec<i32>,
}

impl<'a> DimensionInfo<'a> {
    /// `DimensionInfo(layoutState, gap)`.
    fn new(cell_count: usize, gap: i32, components: Vec<ComponentInfo<'a>>) -> Self {
        assert!(gap >= 0, "invalid gap: {gap}");
        let mut cells: Vec<usize> = components.iter().map(|c| c.cell).collect();
        let mut spans_after_elimination: Vec<usize> = components.iter().map(|c| c.span).collect();
        let mut eliminated = Vec::new();
        eliminate(&mut cells, &mut spans_after_elimination, Some(&mut eliminated));
        let mut info = Self {
            cell_count,
            gap,
            components,
            stretches: vec![1; cell_count],
            spans_after_elimination,
            cell_size_policies: Vec::new(),
        };
        info.cell_size_policies =
            (0..cell_count).map(|cell| info.get_cell_size_policy_impl(cell, &eliminated)).collect();
        info
    }

    /// `getCellSizePolicyImpl`: the policy of the nested grids that take this cell over, else
    /// `SIZEPOLICY_CAN_SHRINK` for a cell `Util.eliminate` drops, else the policy of the components
    /// in it.
    fn get_cell_size_policy_impl(&self, cell_index: usize, eliminated_cells: &[usize]) -> i32 {
        let policy_from_child = self.get_cell_size_policy_from_inheriting(cell_index);
        if policy_from_child != -1 {
            return policy_from_child;
        }
        if eliminated_cells.iter().rev().any(|&cell| cell == cell_index) {
            return GridConstraints::SIZEPOLICY_CAN_SHRINK;
        }
        self.calc_cell_size_policy(cell_index)
    }

    /// `calcCellSizePolicy`: the cell can shrink if every component only in it can; it can grow or
    /// wants to if one component only in it does, or every component over it does.
    fn calc_cell_size_policy(&self, cell_index: usize) -> i32 {
        let mut can_shrink = true;
        let mut can_grow = false;
        let mut want_grow = false;

        let mut weak_can_grow = true;
        let mut weak_want_grow = true;

        let mut count_of_belonging_components = 0;

        for (i, c) in self.components.iter().enumerate() {
            if !c.belongs_cell(cell_index) {
                continue;
            }
            count_of_belonging_components += 1;

            let p = c.size_policy;
            let this_can_shrink = p & GridConstraints::SIZEPOLICY_CAN_SHRINK != 0;
            let this_can_grow = p & GridConstraints::SIZEPOLICY_CAN_GROW != 0;
            let this_want_grow = p & GridConstraints::SIZEPOLICY_WANT_GROW != 0;

            if c.cell == cell_index && self.spans_after_elimination[i] == 1 {
                can_shrink &= this_can_shrink;
                can_grow |= this_can_grow;
                want_grow |= this_want_grow;
            }

            if !this_can_grow {
                weak_can_grow = false;
            }
            if !this_want_grow {
                weak_want_grow = false;
            }
        }

        (if can_shrink { GridConstraints::SIZEPOLICY_CAN_SHRINK } else { 0 })
            | (if can_grow || (count_of_belonging_components > 0 && weak_can_grow) {
                GridConstraints::SIZEPOLICY_CAN_GROW
            } else {
                0
            })
            | (if want_grow || (count_of_belonging_components > 0 && weak_want_grow) {
                GridConstraints::SIZEPOLICY_WANT_GROW
            } else {
                0
            })
    }

    /// `getCellSizePolicyFromInheriting`: the policies, combined, that the nested grids over the cell
    /// taking this grid's cells give their own matching cell; -1 when there are none, or when another
    /// component sits only in the cell.
    fn get_cell_size_policy_from_inheriting(&self, cell_index: usize) -> i32 {
        let mut non_inheriting_components_in_cell = 0;
        let mut policy_from_inheriting = -1;
        for c in self.components.iter().rev() {
            if !c.belongs_cell(cell_index) {
                continue;
            }
            if let Some(grid) = find_aligned_child(c) {
                let policy = grid.info.calc_cell_size_policy(cell_index - c.cell);
                if policy_from_inheriting == -1 {
                    policy_from_inheriting = policy;
                } else {
                    policy_from_inheriting |= policy;
                }
            } else if c.cell == cell_index && c.span == 1 && !c.spacer {
                non_inheriting_components_in_cell += 1;
            }
        }
        if non_inheriting_components_in_cell > 0 {
            return -1;
        }
        policy_from_inheriting
    }
}

/// `DimensionInfo.findAlignedChild`: the component's grid when it takes this grid's cells over.
fn find_aligned_child<'b, 'a>(c: &'b ComponentInfo<'a>) -> Option<&'b GridAxis<'a>> {
    if c.constraints.use_parent_layout { c.grid.as_deref() } else { None }
}

/// `GridLayoutManager` along one axis once `validateInfos` has run: the settings it reads there, its
/// container's insets and the `DimensionInfo`.
struct GridAxis<'a> {
    axis: Axis,
    /// `myMinCellSize`.
    min_cell_size: i32,
    /// `mySameSizeHorizontally` or `mySameSizeVertically`.
    same_size: bool,
    /// `getInsets(container)` plus `myMargin`, before the first cell and after the last.
    leading: i32,
    trailing: i32,
    info: DimensionInfo<'a>,
}

/// The cells of the grid around a nested grid that takes them over (`useParentLayout`), and the
/// nested grid's cell and span in it, as `checkSetSizesFromParent` reads them.
struct ParentCells<'p> {
    xs: &'p [i32],
    widths: &'p [i32],
    cell: usize,
    span: usize,
}

/// `layoutContainer`'s results along one axis.
struct AxisLayout {
    /// `myXs` and `myWidths`, or `myYs` and `myHeights`.
    xs: Vec<i32>,
    widths: Vec<i32>,
    /// Each component's position and length.
    components: Vec<(i32, i32)>,
    /// The layout of each component that is a grid panel.
    nested: Vec<Option<AxisLayout>>,
}

impl<'a> GridAxis<'a> {
    /// `validateInfos` along `axis`, with `inherited_gap` the gap the grids around the container
    /// resolve to (`getHGapImpl`, `getVGapImpl`). Checks the constraints as `addLayoutComponent` does.
    fn new(layout: &'a GridLayoutManager, insets: Insets, items: &'a [Item], axis: Axis, inherited_gap: i32) -> Self {
        let cell_count = axis.cell_count(layout);
        let (cell_name, span_name) = axis.name();
        for item in items {
            let cell = axis.cell(&item.constraints);
            let span = axis.span(&item.constraints);
            assert!(cell < cell_count, "wrong {cell_name}: {cell}");
            assert!(
                span >= 1 && cell + span <= cell_count,
                "wrong {span_name}: {span}; {cell_name}={cell} count={cell_count}"
            );
        }
        let own_gap = axis.gap(layout);
        let gap = if own_gap != -1 { own_gap } else { inherited_gap };
        let components =
            items.iter().filter(|item| item.visible).map(|item| ComponentInfo::new(item, axis, gap)).collect();
        Self {
            axis,
            min_cell_size: layout.min_cell_size,
            same_size: axis.same_size(layout),
            leading: axis.leading(insets) + axis.leading(layout.margin),
            trailing: axis.trailing(insets) + axis.trailing(layout.margin),
            info: DimensionInfo::new(cell_count, gap, components),
        }
    }

    /// `minimumLayoutSize` along the axis.
    fn minimum_layout_size(&self) -> i32 {
        let mut result = self.total_gap();
        let mut sizes = self.get_min_sizes();
        if self.same_size {
            make_same_sizes(&mut sizes);
        }
        result += sum(&sizes);
        result
    }

    /// `preferredLayoutSize` along the axis.
    fn preferred_layout_size(&self) -> i32 {
        let mut result = self.total_gap();
        let mut sizes = self.get_pref_sizes();
        if self.same_size {
            make_same_sizes(&mut sizes);
        }
        result += sum(&sizes);
        result
    }

    /// `getTotalGap` along the axis: the insets, margins and gaps between cells.
    fn total_gap(&self) -> i32 {
        self.leading + self.trailing + count_gap(&self.info, 0, self.info.cell_count)
    }

    /// `layoutContainer` along the axis, in a container `container_size` long: the cells' positions
    /// and sizes, then each component's.
    fn layout_container(&self, container_size: i32, parent: Option<&ParentCells>) -> AxisLayout {
        let info = &self.info;
        let mut xs = vec![0; info.cell_count];
        let mut widths = vec![0; info.cell_count];

        let skip_layout = self.check_set_sizes_from_parent(parent, &mut xs, &mut widths);

        let gap = self.total_gap();
        let size = container_size - gap;
        let pref_size = self.preferred_layout_size() - gap;
        let min_size = self.minimum_layout_size() - gap;

        if !skip_layout {
            let sizes = if self.same_size {
                get_same_sizes(info, size.max(min_size))
            } else if size < pref_size {
                let mut sizes = self.get_min_sizes();
                self.new_do_it(&mut sizes, 0, info.cell_count, size, true);
                sizes
            } else {
                let mut sizes = self.get_pref_sizes();
                self.new_do_it(&mut sizes, 0, info.cell_count, size, false);
                sizes
            };

            let mut x = self.leading;
            for (i, &width) in sizes.iter().enumerate() {
                xs[i] = x;
                widths[i] = width;
                x += width;
                if should_add_gap_after_cell(info, i) {
                    x += info.gap;
                }
            }
        }

        let mut components = Vec::with_capacity(info.components.len());
        for c in &info.components {
            let last = c.cell + c.span - 1;
            let cell_width = xs[last] + widths[last] - xs[c.cell];

            let mut component_size = cell_width;
            if c.constraints.fill & self.axis.fill() == 0 {
                component_size = component_size.min(c.preferred);
            }

            // `Util.adjustSize`.
            component_size = component_size.max(c.adjust_minimum);
            component_size = component_size.min(c.adjust_maximum);

            let anchor = c.constraints.anchor;
            let mut d = 0;
            if anchor & self.axis.anchor_trailing() != 0 {
                d = cell_width - component_size;
            } else if anchor & self.axis.anchor_leading() == 0 {
                d = (cell_width - component_size) / 2;
            }

            let indent = self.axis.indent(c.constraints);
            component_size -= indent;
            d += indent;

            components.push((xs[c.cell] + d, component_size));
        }

        // Swing lays a nested panel out once it has its bounds.
        let nested = info
            .components
            .iter()
            .zip(&components)
            .map(|(c, &(_, length))| {
                c.grid.as_ref().map(|grid| {
                    let parent = c.constraints.use_parent_layout.then_some(ParentCells {
                        xs: &xs,
                        widths: &widths,
                        cell: c.cell,
                        span: c.span,
                    });
                    grid.layout_container(length, parent.as_ref())
                })
            })
            .collect();

        AxisLayout { xs, widths, components, nested }
    }

    /// `checkSetSizesFromParent` along the axis: a grid that takes its parent's cells over, as many as
    /// it has, puts its cells where the parent's lie, from the first one, less its insets and margin
    /// at either end. Returns whether it did (`SKIP_COL`, `SKIP_ROW`).
    fn check_set_sizes_from_parent(&self, parent: Option<&ParentCells>, xs: &mut [i32], widths: &mut [i32]) -> bool {
        let Some(parent) = parent else { return false };
        let count = self.info.cell_count;
        if count != parent.span {
            return false;
        }
        let col = parent.cell;
        xs[0] = self.leading;
        widths[0] = parent.widths[col] - xs[0];
        for i in 1..count {
            xs[i] = parent.xs[i + col] - parent.xs[col];
            widths[i] = parent.widths[i + col];
        }
        widths[count - 1] -= self.trailing;
        true
    }

    /// `getMinSizes`.
    fn get_min_sizes(&self) -> Vec<i32> {
        self.get_min_or_pref_sizes(true)
    }

    /// `getPrefSizes`.
    fn get_pref_sizes(&self) -> Vec<i32> {
        self.get_min_or_pref_sizes(false)
    }

    /// `getMinOrPrefSizes`: each cell's minimum or preferred size. A cell takes the size of the
    /// components only in it, then of the nested grids that take it over; a component over several
    /// cells then widens them, from the last component to the first, as
    /// `getCellsWithHigherPriorities` picks.
    fn get_min_or_pref_sizes(&self, min: bool) -> Vec<i32> {
        let info = &self.info;
        let mut widths = vec![self.min_cell_size; info.cell_count];

        // Components in one cell.
        for i in (0..info.components.len()).rev() {
            let c = &info.components[i];
            if c.span != 1 {
                continue;
            }
            let mut size = if min { get_min2(info, i) } else { c.minimum.max(c.preferred) };
            let gap = count_gap(info, c.cell, c.span);
            size = (size - gap).max(0);
            widths[c.cell] = widths[c.cell].max(size);
        }

        // Components that take this grid's cells over.
        update_sizes_from_children(info, min, &mut widths);

        // Components over several cells.
        let mut to_process = vec![false; info.cell_count];
        for i in (0..info.components.len()).rev() {
            let c = &info.components[i];
            let mut size = if min { get_min2(info, i) } else { c.minimum.max(c.preferred) };
            let gap = count_gap(info, c.cell, c.span);
            size = (size - gap).max(0);

            to_process.fill(false);
            let mut cur_size = 0;
            for j in 0..c.span {
                cur_size += widths[j + c.cell];
                to_process[j + c.cell] = true;
            }
            if cur_size >= size {
                continue;
            }

            let higher_priority_cells = self.get_cells_with_higher_priorities(&to_process, false, &widths);
            distribute(&higher_priority_cells, info, size - cur_size, &mut widths);
        }

        widths
    }

    /// `new_doIt`: grows the cells `cell..cell + span` to `min_width` in all, sharing the room among
    /// the cells `getCellsWithHigherPriorities` picks.
    fn new_do_it(&self, widths: &mut [i32], cell: usize, span: usize, min_width: i32, check_prefs: bool) {
        let mut to_distribute = min_width;
        for width in &widths[cell..cell + span] {
            to_distribute -= width;
        }
        if to_distribute <= 0 {
            return;
        }

        let mut allowed_cells = vec![false; self.info.cell_count];
        allowed_cells[cell..cell + span].fill(true);

        let higher_priority_cells = self.get_cells_with_higher_priorities(&allowed_cells, check_prefs, widths);
        distribute(&higher_priority_cells, &self.info, to_distribute, widths);
    }

    /// `getCellsWithHigherPriorities`: of the allowed cells, those to grow first. With `check_prefs`,
    /// the cells with components that are below their preferred size; else those that want to grow,
    /// else those that can, else those with components, else all of them.
    fn get_cells_with_higher_priorities(&self, allowed_cells: &[bool], check_prefs: bool, widths: &[i32]) -> Vec<bool> {
        let info = &self.info;
        let mut higher_priority_cells = vec![false; allowed_cells.len()];

        if check_prefs {
            // Below the preferred size.
            let prefs = self.get_min_or_pref_sizes(false);
            let found = mark_cells(allowed_cells, &mut higher_priority_cells, |cell| {
                !is_cell_empty(info, cell) && prefs[cell] > widths[cell]
            });
            if found > 0 {
                return higher_priority_cells;
            }
        }

        // Want to grow.
        let found = mark_cells(allowed_cells, &mut higher_priority_cells, |cell| {
            info.cell_size_policies[cell] & GridConstraints::SIZEPOLICY_WANT_GROW != 0
        });
        if found > 0 {
            return higher_priority_cells;
        }

        // Can grow.
        let found = mark_cells(allowed_cells, &mut higher_priority_cells, |cell| {
            info.cell_size_policies[cell] & GridConstraints::SIZEPOLICY_CAN_GROW != 0
        });
        if found > 0 {
            return higher_priority_cells;
        }

        // Not empty.
        let found = mark_cells(allowed_cells, &mut higher_priority_cells, |cell| !is_cell_empty(info, cell));
        if found > 0 {
            return higher_priority_cells;
        }

        // Any.
        mark_cells(allowed_cells, &mut higher_priority_cells, |_| true);
        higher_priority_cells
    }
}

/// One pass of `getCellsWithHigherPriorities`: marks the allowed cells that pass `wanted` and
/// counts them.
fn mark_cells(allowed_cells: &[bool], higher_priority_cells: &mut [bool], wanted: impl Fn(usize) -> bool) -> usize {
    let mut found_cells = 0;
    for (cell, &allowed) in allowed_cells.iter().enumerate() {
        if allowed && wanted(cell) {
            higher_priority_cells[cell] = true;
            found_cells += 1;
        }
    }
    found_cells
}

/// `updateSizesFromChildren` and `updateSizesFromChild`: a nested grid that takes over as many of
/// this grid's cells as it has widens them to its own cells' sizes.
fn update_sizes_from_children(info: &DimensionInfo, min: bool, widths: &mut [i32]) {
    for c in info.components.iter().rev() {
        let Some(child) = find_aligned_child(c) else { continue };
        if c.span == child.info.cell_count {
            let sizes = child.get_min_or_pref_sizes(min);
            for (j, size) in sizes.into_iter().enumerate() {
                widths[c.cell + j] = widths[c.cell + j].max(size);
            }
        }
    }
}

/// `getMin2`: the component's minimum size if it can shrink, else the larger of its minimum and
/// preferred sizes.
fn get_min2(info: &DimensionInfo, component_index: usize) -> i32 {
    let c = &info.components[component_index];
    if c.size_policy & GridConstraints::SIZEPOLICY_CAN_SHRINK != 0 {
        c.minimum
    } else {
        // The minimum size can exceed the preferred one, for example when the constraints set only
        // the minimum.
        c.minimum.max(c.preferred)
    }
}

/// `distribute`: shares `to_distribute` among the marked cells by their stretches (integer
/// division), then hands what the division leaves over one pixel at a time from the first cell.
fn distribute(higher_priority_cells: &[bool], info: &DimensionInfo, mut to_distribute: i32, widths: &mut [i32]) {
    let mut stretches = 0;
    for i in 0..info.cell_count {
        if higher_priority_cells[i] {
            stretches += info.stretches[i];
        }
    }

    let to_distribute_frozen = to_distribute;
    for i in 0..info.cell_count {
        if !higher_priority_cells[i] {
            continue;
        }
        let addon = to_distribute_frozen * info.stretches[i] / stretches;
        widths[i] += addon;
        to_distribute -= addon;
    }

    if to_distribute != 0 {
        for i in 0..info.cell_count {
            if !higher_priority_cells[i] {
                continue;
            }
            widths[i] += 1;
            to_distribute -= 1;
            if to_distribute == 0 {
                break;
            }
        }
    }

    // `IllegalStateException`: the remainder is always smaller than the number of marked cells.
    debug_assert_eq!(to_distribute, 0, "toDistribute = {to_distribute}");
}

/// `countGap`: the gaps after the cells `start_cell..start_cell + cell_count`, the last one left out.
fn count_gap(info: &DimensionInfo, start_cell: usize, cell_count: usize) -> i32 {
    let mut counter = 0;
    for cell_index in (start_cell..(start_cell + cell_count).saturating_sub(1)).rev() {
        if should_add_gap_after_cell(info, cell_index) {
            counter += 1;
        }
    }
    counter * info.gap
}

/// `shouldAddGapAfterCell`: a gap follows a cell that a component (not a spacer) ends in when one
/// starts in the next cell that is not empty, and follows every cell of a nested grid that takes
/// this grid's cells over.
fn should_add_gap_after_cell(info: &DimensionInfo, cell_index: usize) -> bool {
    assert!(cell_index < info.cell_count, "wrong cellIndex: {cell_index}; cellCount={}", info.cell_count);

    let mut ends_in_this = false;
    let mut starts_in_next = false;

    let index_of_next_not_empty = (cell_index + 1..info.cell_count).find(|&i| !is_cell_empty(info, i));

    for c in &info.components {
        if c.spacer {
            continue;
        }
        if c.belongs_cell(cell_index) && find_aligned_child(c).is_some() {
            return true;
        }
        if Some(c.cell) == index_of_next_not_empty {
            starts_in_next = true;
        }
        if c.cell + c.span == cell_index + 1 {
            ends_in_this = true;
        }
    }

    starts_in_next && ends_in_this
}

/// `isCellEmpty`: no component but spacers starts in the cell.
fn is_cell_empty(info: &DimensionInfo, cell_index: usize) -> bool {
    assert!(cell_index < info.cell_count, "wrong cellIndex: {cell_index}; cellCount={}", info.cell_count);
    !info.components.iter().any(|c| c.cell == cell_index && !c.spacer)
}

/// `makeSameSizes`: every size the largest.
fn make_same_sizes(widths: &mut [i32]) {
    let mut max = widths[0];
    for &width in widths.iter() {
        max = width.max(max);
    }
    widths.fill(max);
}

/// `getSameSizes`: `total_width` shared evenly among the cells, the remainder one pixel each to the
/// first.
fn get_same_sizes(info: &DimensionInfo, total_width: i32) -> Vec<i32> {
    let mut widths = vec![0; info.cell_count];
    let count = widths.len() as i32;
    let average = total_width / count;
    let mut rest = total_width % count;
    for width in &mut widths {
        *width = average;
        if rest > 0 {
            *width += 1;
            rest -= 1;
        }
    }
    widths
}

/// `sum`.
fn sum(ints: &[i32]) -> i32 {
    ints.iter().rev().sum()
}

/// `Util.eliminate`: drops the cells no component both starts and ends in, last first, narrowing
/// the spans over them and moving the components after them back. Adds the dropped cells to
/// `eliminated` and returns the number of cells left.
fn eliminate(cell_indices: &mut [usize], spans: &mut [usize], mut eliminated: Option<&mut Vec<usize>>) -> usize {
    let size = cell_indices.len();
    assert_eq!(size, spans.len(), "size mismatch: {size}, {}", spans.len());
    assert!(eliminated.as_ref().is_none_or(|eliminated| eliminated.is_empty()), "eliminated must be empty");

    let mut cell_count = 0;
    for i in 0..size {
        cell_count = cell_count.max(cell_indices[i] + spans[i]);
    }

    for cell in (0..cell_count).rev() {
        // Whether to drop the cell.
        let mut starts = false;
        let mut ends = false;
        for i in 0..size {
            if cell_indices[i] == cell {
                starts = true;
            }
            if cell_indices[i] + spans[i] == cell + 1 {
                ends = true;
            }
        }
        if starts && ends {
            continue;
        }

        if let Some(eliminated) = eliminated.as_deref_mut() {
            eliminated.push(cell);
        }

        for i in 0..size {
            let decrease_span = cell_indices[i] <= cell && cell < cell_indices[i] + spans[i];
            let decrease_index = cell_indices[i] > cell;
            if decrease_span {
                spans[i] -= 1;
            }
            if decrease_index {
                cell_indices[i] -= 1;
            }
        }

        cell_count -= 1;
    }

    cell_count
}

/// Puts the two axes' layouts of the visible items back together, in the order of all the items.
fn combine(items: &[Item], horizontal: AxisLayout, vertical: AxisLayout) -> Layout {
    let AxisLayout { xs, widths, components: columns, nested: nested_columns } = horizontal;
    let AxisLayout { xs: ys, widths: heights, components: rows, nested: nested_rows } = vertical;
    let mut columns = columns.into_iter().zip(nested_columns);
    let mut rows = rows.into_iter().zip(nested_rows);

    let mut bounds = Vec::with_capacity(items.len());
    let mut nested = Vec::with_capacity(items.len());
    for item in items {
        if !item.visible {
            bounds.push(None);
            nested.push(None);
            continue;
        }
        let (((x, width), nested_column), ((y, height), nested_row)) =
            (columns.next().expect("a column per visible item"), rows.next().expect("a row per visible item"));
        bounds.push(Some(Rectangle { x, y, width, height }));
        nested.push(match (&item.component, nested_column, nested_row) {
            (Component::Grid(panel), Some(column), Some(row)) => Some(combine(&panel.items, column, row)),
            _ => None,
        });
    }

    Layout { xs, widths, ys, heights, bounds, nested }
}

#[cfg(test)]
mod tests {
    //! The layout tests of `java/compiler/forms-compiler/testSrc/com/intellij/uiDesigner/core`, then
    //! nested grids, whose expected values come from running `GridLayoutManager` itself.
    //!
    //! The upstream tests size Swing components. Where a test sets no size, the component has Swing's
    //! own, those of an empty component under Metal, the tests' look and feel.

    use super::*;

    const ANCHOR_CENTER: i32 = GridConstraints::ANCHOR_CENTER;
    const ANCHOR_EAST: i32 = GridConstraints::ANCHOR_EAST;
    const ANCHOR_WEST: i32 = GridConstraints::ANCHOR_WEST;
    const ANCHOR_SOUTHEAST: i32 = GridConstraints::ANCHOR_SOUTHEAST;
    const FILL_NONE: i32 = GridConstraints::FILL_NONE;
    const FILL_HORIZONTAL: i32 = GridConstraints::FILL_HORIZONTAL;
    const FILL_BOTH: i32 = GridConstraints::FILL_BOTH;
    const SIZEPOLICY_FIXED: i32 = GridConstraints::SIZEPOLICY_FIXED;
    const SIZEPOLICY_CAN_SHRINK: i32 = GridConstraints::SIZEPOLICY_CAN_SHRINK;
    const SIZEPOLICY_CAN_GROW: i32 = GridConstraints::SIZEPOLICY_CAN_GROW;
    const SIZEPOLICY_WANT_GROW: i32 = GridConstraints::SIZEPOLICY_WANT_GROW;

    const NO_INSETS: Insets = Insets::new(0, 0, 0, 0);

    /// `new JButton().getMinimumSize()`.
    const BUTTON_MINIMUM: Size = Size::new(34, 10);
    /// `new JTextField()`'s minimum and preferred sizes.
    const TEXT_FIELD_SIZE: Size = Size::new(5, 19);
    /// `new JLabel()`'s minimum and preferred sizes.
    const LABEL_SIZE: Size = Size::new(0, 0);
    /// `SpansTest.setDefaults`'s minimum size. Its maximum size, 1000 by 10, plays no part.
    const DEFAULTS_MINIMUM: Size = Size::new(10, 10);

    /// `new GridConstraints(row, column, rowSpan, colSpan, anchor, fill, HSizePolicy, VSizePolicy,
    /// minimumSize, preferredSize, maximumSize, indent)`.
    #[allow(clippy::too_many_arguments)]
    fn gc(
        row: usize,
        column: usize,
        row_span: usize,
        col_span: usize,
        anchor: i32,
        fill: i32,
        h_size_policy: i32,
        v_size_policy: i32,
        minimum_size: Option<Size>,
        preferred_size: Option<Size>,
        maximum_size: Option<Size>,
        indent: i32,
    ) -> GridConstraints {
        GridConstraints::new(row, column, row_span, col_span, anchor, fill, h_size_policy, v_size_policy)
            .with_minimum_size(minimum_size.unwrap_or(GridConstraints::UNSET))
            .with_preferred_size(preferred_size.unwrap_or(GridConstraints::UNSET))
            .with_maximum_size(maximum_size.unwrap_or(GridConstraints::UNSET))
            .with_indent(indent)
    }

    /// `GridLayoutManager(rowCount, columnCount, new Insets(0, 0, 0, 0), hGap, vGap)`.
    fn grid(row_count: usize, column_count: usize, h_gap: i32, v_gap: i32) -> GridLayoutManager {
        GridLayoutManager::with_margin_and_gaps(row_count, column_count, NO_INSETS, h_gap, v_gap)
    }

    fn size(width: i32, height: i32) -> Size {
        Size::new(width, height)
    }

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Option<Rectangle> {
        Some(Rectangle { x, y, width, height })
    }

    fn bounds(layout: &Layout, item: usize) -> Rectangle {
        layout.bounds[item].expect("a visible item")
    }

    /// `horizontalInfo.getCellSizePolicy` for each column.
    fn column_policies(layout: &GridLayoutManager, items: &[Item]) -> Vec<i32> {
        layout.validate_infos(items, NO_INSETS).0.info.cell_size_policies
    }

    #[test]
    fn layout2_test1() {
        // button 1
        // <empty>
        // button 2
        let layout = grid(3, 1, 0, 0);
        let button1 =
            gc(0, 0, 1, 1, ANCHOR_CENTER, FILL_BOTH, SIZEPOLICY_CAN_GROW, SIZEPOLICY_CAN_SHRINK, None, None, None, 0);
        let h_size_policy = SIZEPOLICY_CAN_GROW | SIZEPOLICY_CAN_SHRINK;
        let button2 = gc(2, 0, 1, 1, ANCHOR_CENTER, FILL_BOTH, h_size_policy, SIZEPOLICY_FIXED, None, None, None, 0);
        let items = [Item::new(button1, size(9, 7), size(50, 10)), Item::new(button2, size(15, 6), size(50, 10))];

        assert_eq!(layout.preferred_size(&items, NO_INSETS), size(50, 20));
        assert_eq!(layout.minimum_size(&items, NO_INSETS), size(50, 17));

        let result = layout.layout(&items, NO_INSETS, size(500, 100));
        assert_eq!(bounds(&result, 0).height, 50);
        assert_eq!(bounds(&result, 1).height, 50);
    }

    #[test]
    fn layout3_test1() {
        let layout = grid(2, 1, 0, 0);
        let constraints = |row| {
            gc(row, 0, 1, 1, ANCHOR_CENTER, FILL_BOTH, SIZEPOLICY_WANT_GROW, SIZEPOLICY_FIXED, None, None, None, 0)
        };
        let items = [
            Item::new(constraints(0), DEFAULTS_MINIMUM, size(100, 40)),
            Item::new(constraints(1), DEFAULTS_MINIMUM, size(100, 100)),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).height, 140);
    }

    #[test]
    fn layout4_test1() {
        // button 1  button 3
        // button 2  button 3
        let layout = grid(2, 2, 0, 0);
        let constraints = |row, column, row_span| {
            let policy = SIZEPOLICY_WANT_GROW + SIZEPOLICY_CAN_SHRINK;
            gc(row, column, row_span, 1, ANCHOR_CENTER, FILL_BOTH, SIZEPOLICY_WANT_GROW, policy, None, None, None, 0)
        };
        let items = [
            Item::new(constraints(0, 0, 1), BUTTON_MINIMUM, size(100, 10)),
            Item::new(constraints(1, 0, 1), BUTTON_MINIMUM, size(100, 10)),
            Item::new(constraints(0, 1, 2), BUTTON_MINIMUM, size(100, 200)),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).height, 200);
    }

    /// The constraints of `Layout5Test` and `Layout7Test`: filled, fixed down, with a minimum size
    /// of 0.
    fn fixed_down(row: usize, column: usize, col_span: usize, h_size_policy: i32) -> GridConstraints {
        let minimum = Some(size(0, 0));
        gc(row, column, 1, col_span, ANCHOR_CENTER, FILL_BOTH, h_size_policy, SIZEPOLICY_FIXED, minimum, None, None, 0)
    }

    #[test]
    fn layout5_test1() {
        // label textfield(span 2)
        // textfield(span 2)
        let layout = grid(2, 3, 0, 0);
        let items = [
            Item::new(fixed_down(0, 0, 1, SIZEPOLICY_FIXED), TEXT_FIELD_SIZE, size(10, 30)),
            Item::new(fixed_down(0, 1, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 30)),
            Item::new(fixed_down(1, 0, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 30)),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS), size(110, 60));
    }

    #[test]
    fn layout5_test2() {
        // empty textfield(span 2)
        // textfield(span 2) empty
        let layout = grid(2, 3, 0, 0);
        let items = [
            Item::new(fixed_down(0, 1, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 30)),
            Item::new(fixed_down(1, 0, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 30)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(
            column_policies(&layout, &items),
            [SIZEPOLICY_CAN_SHRINK, SIZEPOLICY_WANT_GROW, SIZEPOLICY_CAN_SHRINK]
        );
        assert_eq!(preferred_size, size(100, 60));

        let result = layout.layout(&items, NO_INSETS, size(400, 100));
        assert_eq!(bounds(&result, 0).width, 400);
        assert_eq!(bounds(&result, 1).width, 400);
    }

    #[test]
    fn layout5_test3() {
        // label textfield(span 2)
        // textfield(span 2) label
        let layout = grid(2, 3, 0, 0);
        let items = [
            Item::new(fixed_down(0, 1, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 30)),
            Item::new(fixed_down(1, 0, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 30)),
            Item::new(fixed_down(0, 0, 1, SIZEPOLICY_FIXED), TEXT_FIELD_SIZE, size(10, 30)),
            Item::new(fixed_down(1, 2, 1, SIZEPOLICY_FIXED), TEXT_FIELD_SIZE, size(10, 30)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(
            column_policies(&layout, &items),
            [SIZEPOLICY_FIXED, SIZEPOLICY_WANT_GROW | SIZEPOLICY_CAN_SHRINK, SIZEPOLICY_FIXED]
        );
        assert_eq!(preferred_size, size(110, 60));

        let result = layout.layout(&items, NO_INSETS, size(400, 100));
        assert_eq!(bounds(&result, 0).width, 390);
        assert_eq!(bounds(&result, 1).width, 390);
        assert_eq!(bounds(&result, 2).width, 10);
        assert_eq!(bounds(&result, 3).width, 10);
    }

    #[test]
    fn layout6_test1() {
        // control(min size 10) control(same) control(same)
        let layout = grid(2, 3, 0, 0);
        let items: Vec<Item> = (0..3)
            .map(|column| Item::new(fixed_down(0, column, 1, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(10, 30)))
            .collect();

        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 30);
        for width in 31..100 {
            layout.layout(&items, NO_INSETS, size(width, 30));
        }
    }

    #[test]
    fn layout7_test1() {
        // label | text field
        //    scroll pane
        let layout = grid(2, 2, 0, 0);
        let items = [
            Item::new(fixed_down(0, 0, 1, SIZEPOLICY_FIXED), LABEL_SIZE, size(50, 10)),
            Item::new(fixed_down(0, 1, 1, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(100, 10)),
            Item::new(fixed_down(1, 0, 2, SIZEPOLICY_WANT_GROW), TEXT_FIELD_SIZE, size(503, 10)),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS).width, 503);
        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 503);

        let result = layout.layout(&items, NO_INSETS, size(503, 100));
        assert_eq!(bounds(&result, 0).width, 50);
        assert_eq!(bounds(&result, 1).width, 453);
    }

    #[test]
    fn layout8_test1() {
        // label 1 (pref=100, min=10, can shrink, can grow) | label 2 (pref=100, min=10, can shrink)
        //                                            (can grow, want grow)
        let layout = grid(2, 2, 0, 0);
        let constraints = |row, column, col_span, h_size_policy, preferred_size| {
            let (anchor, fill, v_size_policy) = (ANCHOR_CENTER, FILL_BOTH, SIZEPOLICY_FIXED);
            gc(row, column, 1, col_span, anchor, fill, h_size_policy, v_size_policy, None, preferred_size, None, 0)
        };
        let items = [
            Item::new(
                constraints(0, 0, 1, SIZEPOLICY_CAN_SHRINK + SIZEPOLICY_CAN_GROW, None),
                size(10, 10),
                size(100, 10),
            ),
            Item::new(constraints(0, 1, 1, SIZEPOLICY_CAN_SHRINK, None), size(10, 10), size(100, 10)),
            Item::new(
                constraints(
                    1,
                    0,
                    2,
                    SIZEPOLICY_CAN_SHRINK + SIZEPOLICY_CAN_GROW + SIZEPOLICY_WANT_GROW,
                    Some(size(150, -1)),
                ),
                LABEL_SIZE,
                LABEL_SIZE,
            ),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS).width, 20);
        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 200);

        let widths = |panel_width| {
            let result = layout.layout(&items, NO_INSETS, size(panel_width, 100));
            (bounds(&result, 0).width, bounds(&result, 1).width)
        };
        // Minimum.
        assert_eq!(widths(20), (10, 10));
        // Between minimum and preferred.
        assert_eq!(widths(76), (38, 38));
        // Preferred less 1.
        assert_eq!(widths(199), (100, 99));
        // Preferred.
        assert_eq!(widths(200), (100, 100));
        // Preferred plus 1.
        assert_eq!(widths(201), (101, 100));
        // Preferred plus a few.
        assert_eq!(widths(205), (105, 100));
    }

    /// `GapsTest` and `SpansTest`'s constraints: filled across, fixed down.
    fn across(row: usize, column: usize, col_span: usize, h_size_policy: i32) -> GridConstraints {
        let (anchor, fill) = (ANCHOR_CENTER, FILL_HORIZONTAL);
        gc(row, column, 1, col_span, anchor, fill, h_size_policy, SIZEPOLICY_FIXED, None, None, None, 0)
    }

    #[test]
    fn gaps_test1() {
        let layout = grid(1, 2, 10, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(100, 20)),
            Item::new(across(0, 1, 1, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(100, 20)),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 210);
    }

    #[test]
    fn gaps_test2() {
        // field (span 2) | field (span 1)
        let layout = grid(1, 3, 7, 0);
        let items = [
            Item::new(across(0, 0, 2, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(100, 40)),
            Item::new(across(0, 2, 1, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(100, 40)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 207);

        let result = layout.layout(&items, NO_INSETS, preferred_size);
        assert_eq!(result.bounds, [rect(0, 0, 100, 40), rect(107, 0, 100, 40)]);
    }

    /// `GapsTest.test3` and `test3a`'s buttons:
    /// btn1   |    btn2  | btn4
    /// btn3 (span 2)    |
    fn gaps_test3_items() -> [Item; 4] {
        [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
            Item::new(across(0, 1, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
            Item::new(across(1, 0, 2, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
            Item::new(across(0, 2, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
        ]
    }

    #[test]
    fn gaps_test3() {
        let layout = grid(2, 3, 7, 0);
        let items = gaps_test3_items();

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 314);
        layout.layout(&items, NO_INSETS, preferred_size);
    }

    #[test]
    fn gaps_test3a() {
        let layout = grid(2, 3, 1000, 0);
        let items = gaps_test3_items();

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 2300);
        layout.layout(&items, NO_INSETS, preferred_size);
    }

    #[test]
    fn gaps_test3b() {
        // btn1   |    btn2
        // btn3 (span 2)
        let layout = grid(2, 3, 1000, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
            Item::new(across(0, 1, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
            Item::new(across(1, 0, 2, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 20)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 1200);
        layout.layout(&items, NO_INSETS, preferred_size);
    }

    #[test]
    fn gaps_test4() {
        // btn1
        // -----
        // empty
        // ----
        // btn2
        let layout = grid(3, 1, 0, 7);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 40)),
            Item::new(across(2, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 40)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.height, 87);
        layout.layout(&items, NO_INSETS, preferred_size);
    }

    #[test]
    fn gaps_test5() {
        // btn1
        // -----
        // spacer
        // ----
        // btn2
        let layout = grid(3, 1, 0, 7);
        let spacer =
            gc(1, 0, 1, 1, ANCHOR_CENTER, FILL_HORIZONTAL, SIZEPOLICY_FIXED, SIZEPOLICY_WANT_GROW, None, None, None, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 40)),
            Item::spacer(spacer),
            Item::new(across(2, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 40)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.height, 87);
        layout.layout(&items, NO_INSETS, preferred_size);
    }

    #[test]
    fn gaps_test6() {
        // btn1
        // ----- (very big gap)
        // btn2
        let layout = grid(2, 1, 0, 500);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 40)),
            Item::new(across(1, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(100, 40)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.height, 580);
        layout.layout(&items, NO_INSETS, preferred_size);
    }

    #[test]
    fn spans_test1() {
        // button(can grow) | text field (want grow)
        // text field (want grow, span 2)
        let layout = grid(2, 2, 0, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(80, 10)),
            Item::new(across(0, 1, 1, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(50, 10)),
            Item::new(across(1, 0, 2, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, TEXT_FIELD_SIZE),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 130);

        let result = layout.layout(&items, NO_INSETS, size(500, 0));
        assert_eq!(bounds(&result, 2).width, 500);
        assert_eq!(bounds(&result, 0).width, 80);
        assert_eq!(bounds(&result, 1).width, 420);
    }

    #[test]
    fn spans_test2() {
        // button(can grow) | text field (can grow)
        // text field (want grow, span 2)
        let layout = grid(2, 2, 0, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(80, 10)),
            Item::new(across(0, 1, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(80, 10)),
            Item::new(across(1, 0, 2, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, TEXT_FIELD_SIZE),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 160);

        let result = layout.layout(&items, NO_INSETS, size(500, 0));
        assert_eq!(bounds(&result, 2).width, 500);
        assert_eq!(bounds(&result, 0).width, 250);
        assert_eq!(bounds(&result, 1).width, 250);
    }

    #[test]
    fn spans_test3() {
        // button(can grow) | text field (want grow, span 2)
        let layout = grid(1, 3, 0, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(80, 10)),
            Item::new(across(0, 1, 2, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(110, 10)),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 190);

        let result = layout.layout(&items, NO_INSETS, size(500, 0));
        assert_eq!(bounds(&result, 0).width, 80);
        assert_eq!(bounds(&result, 1).width, 420);
    }

    #[test]
    fn spans_test4() {
        // button (can grow, span 2 )       | text field 1 (span 1)
        // text field 2 (want grow, span 2) | empty
        let layout = grid(2, 3, 0, 0);
        let items = [
            Item::new(across(0, 0, 2, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(50, 10)),
            Item::new(across(0, 2, 1, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(110, 10)),
            Item::new(across(1, 0, 2, SIZEPOLICY_WANT_GROW), DEFAULTS_MINIMUM, size(110, 10)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(
            column_policies(&layout, &items),
            [SIZEPOLICY_WANT_GROW | SIZEPOLICY_CAN_GROW, SIZEPOLICY_CAN_SHRINK, SIZEPOLICY_WANT_GROW]
        );
        assert_eq!(preferred_size.width, 220);

        let result = layout.layout(&items, NO_INSETS, size(500, 0));
        assert_eq!(bounds(&result, 0).width, 250);
        assert_eq!(bounds(&result, 1).width, 250);
        assert_eq!(bounds(&result, 2).width, 250);
    }

    #[test]
    fn indent_test_simple() {
        let layout = grid(1, 1, 0, 0);
        let h_size_policy = SIZEPOLICY_WANT_GROW | SIZEPOLICY_CAN_SHRINK;
        let constraints =
            gc(0, 0, 1, 1, ANCHOR_CENTER, FILL_BOTH, h_size_policy, SIZEPOLICY_FIXED, None, None, None, 1);
        let items = [Item::new(constraints, size(5, 20), size(10, 20))];

        assert_eq!(layout.minimum_size(&items, NO_INSETS).width, 15);
        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 20);

        let result = layout.layout(&items, NO_INSETS, size(100, 100));
        assert_eq!(bounds(&result, 0).x, 10);
        assert_eq!(bounds(&result, 0).width, 90);
    }

    /// `PrefSizeTest`'s constraints: filled, able to shrink and grow across, fixed down.
    fn shrink_and_grow(column: usize) -> GridConstraints {
        let h_size_policy = SIZEPOLICY_CAN_SHRINK | SIZEPOLICY_CAN_GROW;
        gc(0, column, 1, 1, ANCHOR_CENTER, FILL_BOTH, h_size_policy, SIZEPOLICY_FIXED, None, None, None, 0)
    }

    #[test]
    fn pref_size_test1() {
        // control(min size 110, pref size 120) control(min size 215, pref size 225)
        let layout = grid(1, 2, 0, 0);
        let items = [
            Item::new(shrink_and_grow(0), size(110, 10), size(120, 10)),
            Item::new(shrink_and_grow(1), size(215, 10), size(225, 10)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 345);
        assert_eq!(layout.minimum_size(&items, NO_INSETS).width, 325);

        let result = layout.layout(&items, NO_INSETS, preferred_size);
        assert_eq!(bounds(&result, 0).width, 120);
        assert_eq!(bounds(&result, 1).width, 225);

        layout.layout(&items, NO_INSETS, size(400, preferred_size.width));
    }

    #[test]
    fn pref_size_test2() {
        // The designer's constructor: cells at least 20 pixels.
        let mut layout = GridLayoutManager::new(1, 3);
        layout.h_gap = 0;
        layout.v_gap = 0;
        let items = [
            Item::new(shrink_and_grow(0), TEXT_FIELD_SIZE, size(100, 10)),
            Item::new(shrink_and_grow(1), TEXT_FIELD_SIZE, size(200, 10)),
        ];

        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 300 + 20);

        let result = layout.layout(&items, NO_INSETS, preferred_size);
        assert_eq!(bounds(&result, 0).width, 100);
        assert_eq!(bounds(&result, 1).width, 200);

        layout.layout(&items, NO_INSETS, size(270, preferred_size.height));
    }

    /// `EliminateTest.doTest`: each component's cell and span before and after `Util.eliminate`.
    fn eliminate_test(src: &[[usize; 2]], expected: &[[usize; 2]]) {
        let mut cells: Vec<usize> = src.iter().map(|&[cell, _]| cell).collect();
        let mut spans: Vec<usize> = src.iter().map(|&[_, span]| span).collect();
        eliminate(&mut cells, &mut spans, None);
        let result: Vec<[usize; 2]> = cells.into_iter().zip(spans).map(|(cell, span)| [cell, span]).collect();
        assert_eq!(result, expected);
    }

    #[test]
    fn eliminate_test1() {
        // 11
        //  2
        eliminate_test(&[[0, 2], [1, 1]], &[[0, 1], [0, 1]]);
    }

    #[test]
    fn eliminate_test2() {
        // 111
        //  2
        eliminate_test(&[[0, 3], [1, 1]], &[[0, 1], [0, 1]]);
    }

    #[test]
    fn eliminate_test3() {
        // 11
        // 2
        eliminate_test(&[[0, 2], [0, 1]], &[[0, 1], [0, 1]]);
    }

    #[test]
    fn eliminate_test4() {
        // 12
        // 33
        eliminate_test(&[[0, 1], [1, 1], [0, 2]], &[[0, 1], [1, 1], [0, 2]]);
    }

    #[test]
    fn eliminate_test5() {
        // 112
        //  333
        eliminate_test(&[[0, 2], [2, 1], [1, 3]], &[[0, 1], [1, 1], [0, 2]]);
    }

    #[test]
    fn eliminate_test7() {
        // 11 222
        //  3333
        eliminate_test(&[[0, 2], [3, 3], [1, 4]], &[[0, 1], [1, 1], [0, 2]]);
    }

    #[test]
    fn eliminate_test8() {
        //   111
        // 222
        eliminate_test(&[[2, 3], [0, 3]], &[[0, 1], [0, 1]]);
    }

    #[test]
    fn eliminate_test9() {
        // 1 22
        // 333
        eliminate_test(&[[0, 1], [2, 2], [0, 3]], &[[0, 1], [1, 1], [0, 2]]);
    }

    #[test]
    fn eliminate_test9a() {
        // 122
        // 33
        eliminate_test(&[[0, 1], [1, 2], [0, 2]], &[[0, 1], [1, 1], [0, 2]]);
    }

    #[test]
    fn eliminate_test10() {
        // 1 2
        eliminate_test(&[[0, 1], [2, 1]], &[[0, 1], [1, 1]]);
    }

    #[test]
    fn empty_panel_test1() {
        let layout = grid(2, 3, 0, 0);
        let mut items = Vec::new();

        assert_eq!(layout.preferred_size(&items, NO_INSETS), size(0, 0));
        let result = layout.layout(&items, NO_INSETS, size(90, 200));
        assert_eq!(result.xs, [0, 30, 60]);
        assert_eq!(result.widths, [30, 30, 30]);
        assert_eq!(result.ys, [0, 100]);
        assert_eq!(result.heights, [100, 100]);

        // Add a component.
        let constraints =
            gc(0, 1, 1, 2, ANCHOR_CENTER, FILL_BOTH, SIZEPOLICY_CAN_GROW, SIZEPOLICY_FIXED, None, None, None, 0);
        items.push(Item::new(constraints, DEFAULTS_MINIMUM, size(100, 40)));
        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size, size(100, 40));

        let result = layout.layout(&items, NO_INSETS, preferred_size);
        assert_eq!(bounds(&result, 0).width, 100);
        assert_eq!(result.ys, [0, 40]);
        assert_eq!(result.heights, [40, 0]);
        assert_eq!(result.xs, [0, 0, 100]);
        assert_eq!(result.widths, [0, 100, 0]);
    }

    /// `EqualSizeCellsTest`'s constraints: filled, able to shrink and wanting to grow one way, fixed
    /// the other.
    fn want_grow(row: usize, column: usize, across: bool) -> GridConstraints {
        let grow = SIZEPOLICY_WANT_GROW | SIZEPOLICY_CAN_SHRINK;
        let (h_size_policy, v_size_policy) = if across { (grow, SIZEPOLICY_FIXED) } else { (SIZEPOLICY_FIXED, grow) };
        gc(row, column, 1, 1, ANCHOR_CENTER, FILL_BOTH, h_size_policy, v_size_policy, None, None, None, 0)
    }

    #[test]
    fn equal_size_cells_test1() {
        // field1 | field2 | field3
        let layout = grid(1, 3, 7, 0).with_same_sizes(true, false);
        let items = [
            Item::new(want_grow(0, 0, true), size(5, 20), size(10, 20)),
            Item::new(want_grow(0, 1, true), size(25, 20), size(50, 20)),
            Item::new(want_grow(0, 2, true), size(70, 20), size(100, 20)),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS).width, 70 + 7 + 70 + 7 + 70);
        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.width, 100 + 7 + 100 + 7 + 100);

        let result = layout.layout(&items, NO_INSETS, preferred_size);
        let widths: Vec<i32> = (0..3).map(|i| bounds(&result, i).width).collect();
        assert_eq!(widths, [100, 100, 100]);

        let result = layout.layout(&items, NO_INSETS, size(1000, 1000));
        let widths: Vec<i32> = (0..3).map(|i| bounds(&result, i).width).collect();
        assert_eq!(widths, [329, 329, 328]);
    }

    #[test]
    fn equal_size_cells_test2() {
        // field1
        // ------
        // field2
        // ------
        // field3
        let layout = grid(3, 1, 0, 7).with_same_sizes(false, true);
        let items = [
            Item::new(want_grow(0, 0, false), size(20, 5), size(20, 10)),
            Item::new(want_grow(1, 0, false), size(20, 25), size(20, 50)),
            Item::new(want_grow(2, 0, false), size(20, 70), size(20, 100)),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS).height, 70 + 7 + 70 + 7 + 70);
        let preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(preferred_size.height, 100 + 7 + 100 + 7 + 100);

        let result = layout.layout(&items, NO_INSETS, preferred_size);
        let heights: Vec<i32> = (0..3).map(|i| bounds(&result, i).height).collect();
        assert_eq!(heights, [100, 100, 100]);
    }

    #[test]
    fn text_areas_test1() {
        // label   |    label
        // text area (span 2)
        //
        // The text area is `new JTextArea()` with line wrap, 101 by 15 (1 by 15 at least) on Java 9
        // and later. The upstream test also checks that laying it out leaves its preferred height be;
        // here the sizes are fixed.
        let text_area = (size(1, 15), size(101, 15));
        let layout = grid(2, 2, 0, 0);
        let label = |column| {
            let (anchor, fill, policy) = (ANCHOR_CENTER, FILL_HORIZONTAL, SIZEPOLICY_FIXED);
            gc(0, column, 1, 1, anchor, fill, policy, policy, None, None, None, 0)
        };
        let policy = SIZEPOLICY_CAN_SHRINK | SIZEPOLICY_CAN_GROW;
        let items = [
            Item::new(label(0), LABEL_SIZE, size(15, 20)),
            Item::new(label(1), LABEL_SIZE, size(15, 20)),
            Item::new(
                gc(1, 0, 1, 2, ANCHOR_CENTER, FILL_BOTH, policy, policy, None, None, None, 0),
                text_area.0,
                text_area.1,
            ),
        ];

        let initial_preferred_size = layout.preferred_size(&items, NO_INSETS);
        assert_eq!(initial_preferred_size, size(text_area.1.width, 20 + text_area.1.height));
        layout.layout(&items, NO_INSETS, initial_preferred_size);
        assert_eq!(layout.preferred_size(&items, NO_INSETS), initial_preferred_size);
    }

    #[test]
    fn text_areas_test2() {
        // textfield1 | textfield2
        //  textfield3 (span 2)
        let layout = grid(2, 2, 11, 0);
        let items = [
            Item::new(across(0, 0, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(15, 20)),
            Item::new(across(0, 1, 1, SIZEPOLICY_CAN_GROW), DEFAULTS_MINIMUM, size(15, 20)),
            Item::new(
                gc(1, 0, 1, 2, ANCHOR_CENTER, FILL_BOTH, SIZEPOLICY_CAN_GROW, SIZEPOLICY_FIXED, None, None, None, 0),
                DEFAULTS_MINIMUM,
                size(100, 20),
            ),
        ];

        assert_eq!(layout.preferred_size(&items, NO_INSETS).width, 100);
    }

    // Nested grids. No upstream test covers them: the expected values are what `GridLayoutManager`
    // gives the same panels, each nested panel laid out after its parent as Swing validates them.

    /// A component of these minimum and preferred sizes.
    fn component(constraints: GridConstraints, minimum: (i32, i32), preferred: (i32, i32)) -> Item {
        Item::new(constraints, size(minimum.0, minimum.1), size(preferred.0, preferred.1))
    }

    fn plain(row: usize, column: usize, anchor: i32, fill: i32, h_policy: i32, v_policy: i32) -> GridConstraints {
        GridConstraints::new(row, column, 1, 1, anchor, fill, h_policy, v_policy)
    }

    /// The minimum and preferred sizes the grid reads of its nested grid panel.
    fn nested_sizes(layout: &GridLayoutManager, items: &[Item], insets: Insets) -> (Size, Size) {
        let (horizontal, vertical) = layout.validate_infos(items, insets);
        let nested = |axis: &GridAxis| {
            let c = axis.info.components.iter().find(|c| c.grid.is_some()).expect("a nested grid");
            (c.minimum, c.preferred)
        };
        let ((min_width, pref_width), (min_height, pref_height)) = (nested(&horizontal), nested(&vertical));
        (size(min_width, min_height), size(pref_width, pref_height))
    }

    fn assert_cells(layout: &Layout, xs: &[i32], widths: &[i32], ys: &[i32], heights: &[i32]) {
        assert_eq!((&layout.xs[..], &layout.widths[..]), (xs, widths), "columns");
        assert_eq!((&layout.ys[..], &layout.heights[..]), (ys, heights), "rows");
    }

    #[test]
    fn nested_grid_takes_columns_over() {
        // label | field
        // nested grid (span 2, use parent layout): label | field
        // Gaps of -1 everywhere: the defaults, 10 and 5.
        let constraints = GridConstraints::new(1, 0, 1, 2, ANCHOR_CENTER, FILL_BOTH, 3, 3).with_use_parent_layout(true);
        let nested = GridPanel {
            layout: GridLayoutManager::with_margin_and_gaps(1, 2, NO_INSETS, -1, -1),
            insets: NO_INSETS,
            items: vec![
                component(plain(0, 0, ANCHOR_WEST, FILL_NONE, 0, 0), (60, 15), (60, 15)),
                component(plain(0, 1, ANCHOR_WEST, FILL_HORIZONTAL, 5, 0), (40, 20), (80, 20)),
            ],
        };
        let layout = GridLayoutManager::with_margin_and_gaps(2, 2, Insets::new(5, 6, 7, 8), -1, -1);
        let items = [
            component(plain(0, 0, ANCHOR_WEST, FILL_NONE, 0, 0), (30, 15), (40, 15)),
            component(plain(0, 1, ANCHOR_WEST, FILL_HORIZONTAL, 5, 0), (50, 20), (100, 20)),
            Item::grid(constraints, nested),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS), size(134, 57));
        assert_eq!(layout.preferred_size(&items, NO_INSETS), size(184, 57));
        assert_eq!(nested_sizes(&layout, &items, NO_INSETS), (size(110, 20), size(150, 20)));

        let result = layout.layout(&items, NO_INSETS, size(300, 100));
        assert_cells(&result, &[6, 76], &[60, 216], &[5, 52], &[42, 41]);
        assert_eq!(result.bounds, [rect(6, 18, 40, 15), rect(76, 16, 216, 20), rect(6, 52, 286, 41)]);
        let nested = result.nested[2].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0, 70], &[60, 216], &[0], &[41]);
        assert_eq!(nested.bounds, [rect(0, 13, 60, 15), rect(70, 10, 216, 20)]);
        assert_eq!(result.nested[..2], [None, None]);

        let result = layout.layout(&items, NO_INSETS, size(150, 50));
        assert_cells(&result, &[6, 76], &[60, 66], &[5, 30], &[20, 20]);
        assert_eq!(result.bounds, [rect(6, 7, 40, 15), rect(76, 5, 66, 20), rect(6, 30, 136, 20)]);
        let nested = result.nested[2].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0, 70], &[60, 66], &[0], &[20]);
        assert_eq!(nested.bounds, [rect(0, 2, 60, 15), rect(70, 0, 66, 20)]);

        // Below the minimum size.
        let result = layout.layout(&items, NO_INSETS, size(100, 40));
        assert_cells(&result, &[6, 76], &[60, 50], &[5, 30], &[20, 20]);
        assert_eq!(result.bounds, [rect(6, 7, 40, 15), rect(76, 5, 50, 20), rect(6, 30, 120, 20)]);
        let nested = result.nested[2].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0, 70], &[60, 50], &[0], &[20]);
        assert_eq!(nested.bounds, [rect(0, 2, 60, 15), rect(70, 0, 50, 20)]);
    }

    #[test]
    fn nested_grid_inherits_gaps() {
        // label (east) | field (span 2, indent 2)
        // nested grid (span 2)       | hidden
        // The nested grid, with gaps of -1, takes the outer grid's 7 and 3; a spacer fills its second
        // row.
        let nested = GridPanel {
            layout: GridLayoutManager::with_margin_and_gaps(2, 2, Insets::all(1), -1, -1),
            insets: Insets::new(2, 3, 4, 5),
            items: vec![
                component(plain(0, 0, ANCHOR_CENTER, FILL_NONE, 3, 0), (10, 10), (30, 10)),
                component(plain(0, 1, ANCHOR_CENTER, FILL_BOTH, 4, 0), (10, 10), (30, 10)),
                Item::spacer(GridConstraints::new(1, 0, 1, 2, ANCHOR_CENTER, FILL_NONE, 0, 4)),
            ],
        };
        let layout = GridLayoutManager::with_margin_and_gaps(2, 3, NO_INSETS, 7, 3);
        let insets = Insets::new(1, 2, 3, 4);
        let items = [
            component(plain(0, 0, ANCHOR_EAST, FILL_NONE, 0, 0), (20, 10), (40, 10)),
            component(
                GridConstraints::new(0, 1, 1, 2, ANCHOR_WEST, FILL_HORIZONTAL, 4, 0).with_indent(2),
                (20, 10),
                (60, 12),
            ),
            component(plain(1, 2, ANCHOR_CENTER, FILL_BOTH, 4, 4), (500, 500), (500, 500)).with_visible(false),
            Item::grid(GridConstraints::new(1, 0, 1, 2, ANCHOR_CENTER, FILL_BOTH, 3, 3), nested),
        ];

        assert_eq!(layout.minimum_size(&items, insets), size(133, 37));
        assert_eq!(layout.preferred_size(&items, insets), size(133, 37));
        assert_eq!(nested_sizes(&layout, &items, insets), (size(57, 18), size(77, 18)));

        let result = layout.layout(&items, insets, size(200, 80));
        assert_cells(&result, &[2, 49, 196], &[40, 147, 0], &[1, 16], &[12, 61]);
        assert_eq!(result.bounds, [rect(2, 2, 40, 10), rect(69, 1, 127, 12), None, rect(2, 16, 194, 61)]);
        let nested = result.nested[3].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[4, 41], &[30, 147], &[3, 13], &[10, 43]);
        assert_eq!(nested.bounds, [rect(4, 3, 30, 10), rect(41, 3, 147, 10), rect(96, 34, 0, 0)]);

        let result = layout.layout(&items, insets, size(60, 30));
        assert_cells(&result, &[2, 49, 129], &[40, 80, 0], &[1, 16], &[12, 18]);
        assert_eq!(result.bounds, [rect(2, 2, 40, 10), rect(69, 1, 60, 12), None, rect(2, 16, 127, 18)]);
        let nested = result.nested[3].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[4, 41], &[30, 80], &[3, 13], &[10, 0]);
        assert_eq!(nested.bounds, [rect(4, 3, 30, 10), rect(41, 3, 80, 10), rect(62, 13, 0, 0)]);
    }

    #[test]
    fn nested_grid_takes_rows_over_in_same_size_columns() {
        // field | field | nested grid (2 rows, use parent layout)
        // field (span 2)  |
        let nested = GridPanel {
            layout: GridLayoutManager::with_margin_and_gaps(2, 1, NO_INSETS, 9, 9),
            insets: NO_INSETS,
            items: vec![
                component(plain(0, 0, ANCHOR_CENTER, FILL_BOTH, 4, 3), (15, 10), (25, 12)),
                component(plain(1, 0, ANCHOR_CENTER, FILL_BOTH, 4, 4), (15, 10), (25, 30)),
            ],
        };
        let layout = GridLayoutManager::with_margin_and_gaps(2, 3, NO_INSETS, 4, 2).with_same_sizes(true, false);
        let items = [
            component(plain(0, 0, ANCHOR_CENTER, FILL_BOTH, 3, 0), (10, 10), (20, 10)),
            component(plain(0, 1, ANCHOR_CENTER, FILL_BOTH, 3, 0), (10, 10), (20, 10)),
            component(GridConstraints::new(1, 0, 1, 2, ANCHOR_CENTER, FILL_BOTH, 3, 0), (10, 10), (20, 10)),
            Item::grid(
                GridConstraints::new(0, 2, 2, 1, ANCHOR_CENTER, FILL_BOTH, 3, 3).with_use_parent_layout(true),
                nested,
            ),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS), size(83, 49));
        assert_eq!(layout.preferred_size(&items, NO_INSETS), size(83, 51));
        assert_eq!(nested_sizes(&layout, &items, NO_INSETS), (size(25, 49), size(25, 51)));

        let result = layout.layout(&items, NO_INSETS, size(120, 90));
        assert_cells(&result, &[0, 42, 83], &[38, 37, 37], &[0, 38], &[36, 52]);
        assert_eq!(result.bounds, [rect(0, 0, 38, 36), rect(42, 0, 37, 36), rect(0, 38, 79, 52), rect(83, 0, 37, 90)]);
        let nested = result.nested[3].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0], &[37], &[0, 38], &[36, 52]);
        assert_eq!(nested.bounds, [rect(0, 0, 37, 36), rect(0, 38, 37, 52)]);

        let result = layout.layout(&items, NO_INSETS, size(40, 20));
        assert_cells(&result, &[0, 29, 58], &[25, 25, 25], &[0, 16], &[14, 33]);
        assert_eq!(result.bounds, [rect(0, 0, 25, 14), rect(29, 0, 25, 14), rect(0, 16, 54, 33), rect(58, 0, 25, 49)]);
        let nested = result.nested[3].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0], &[25], &[0, 16], &[14, 33]);
        assert_eq!(nested.bounds, [rect(0, 0, 25, 14), rect(0, 16, 25, 33)]);
    }

    #[test]
    fn nested_designer_grid_takes_columns_but_not_rows_over() {
        // label (west)
        // nested grid (span 2, 2 rows, use parent layout)
        //         | small (south-east)
        // The designer's constructor: gaps of 10 and 5, cells at least 20 pixels.
        let nested = GridPanel {
            layout: GridLayoutManager::new(2, 2),
            insets: NO_INSETS,
            items: vec![
                component(plain(0, 0, ANCHOR_CENTER, FILL_HORIZONTAL, 3, 0), (5, 5), (50, 10)),
                component(plain(1, 1, ANCHOR_CENTER, FILL_HORIZONTAL, 4, 0), (5, 5), (25, 10)),
            ],
        };
        let layout = GridLayoutManager::new(3, 2);
        let items = [
            component(plain(0, 0, ANCHOR_WEST, FILL_NONE, 0, 0), (10, 10), (30, 10)),
            Item::grid(
                GridConstraints::new(1, 0, 1, 2, ANCHOR_CENTER, FILL_BOTH, 3, 3).with_use_parent_layout(true),
                nested,
            ),
            component(plain(2, 1, ANCHOR_SOUTHEAST, FILL_NONE, 0, 0), (10, 10), (10, 10)),
        ];

        assert_eq!(layout.minimum_size(&items, NO_INSETS), size(65, 95));
        assert_eq!(layout.preferred_size(&items, NO_INSETS), size(85, 95));
        assert_eq!(nested_sizes(&layout, &items, NO_INSETS), (size(55, 45), size(85, 45)));

        let result = layout.layout(&items, NO_INSETS, size(200, 150));
        assert_cells(&result, &[0, 118], &[108, 82], &[0, 44, 112], &[39, 63, 38]);
        assert_eq!(result.bounds, [rect(0, 14, 30, 10), rect(0, 44, 200, 63), rect(190, 140, 10, 10)]);
        let nested = result.nested[1].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0, 118], &[108, 82], &[0, 34], &[29, 29]);
        assert_eq!(nested.bounds, [rect(0, 9, 108, 10), rect(118, 43, 82, 10)]);

        let result = layout.layout(&items, NO_INSETS, size(50, 50));
        assert_cells(&result, &[0, 40], &[30, 25], &[0, 25, 75], &[20, 45, 20]);
        assert_eq!(result.bounds, [rect(0, 5, 30, 10), rect(0, 25, 65, 45), rect(55, 85, 10, 10)]);
        let nested = result.nested[1].as_ref().expect("the nested grid's layout");
        assert_cells(nested, &[0, 40], &[30, 25], &[0, 25], &[20, 20]);
        assert_eq!(nested.bounds, [rect(0, 5, 30, 10), rect(40, 30, 25, 10)]);
    }
}
