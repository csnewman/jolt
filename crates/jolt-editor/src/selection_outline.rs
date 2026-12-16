// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/view/BackgroundOutline.kt
// - platform/platform-impl/src/com/intellij/openapi/editor/impl/view/HighlighterVisualModel.kt (cornerRadius)

//! The outline of a rounded, hugging selection: the selected part of each line is a row, rows
//! that overlap merge into one shape, and every corner of a shape is rounded by a quadratic curve
//! with its control point at the corner, cut inside at convex corners and filleted outside at
//! concave ones.

/// A row: a line's selected part, `left..right` by `top..bottom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// `HighlighterVisualModel.cornerRadius`.
pub fn corner_radius(line_height: f32) -> f32 {
    line_height / 6.
}

/// `DeviceGrid`: a coordinate on the nearest device pixel boundary.
pub fn snap(value: f32, scale: f32) -> f32 {
    (value * scale + 0.5).floor() / scale
}

/// The shapes of consecutive rows (top to bottom, each starting where the previous ended): rows
/// that overlap horizontally join; others start a new shape. Each shape is a polygon, clockwise
/// on screen, without collinear points.
pub fn shapes(rows: &[Row]) -> Vec<Vec<(f32, f32)>> {
    let mut groups: Vec<Vec<Row>> = Vec::new();
    for row in rows.iter().copied().filter(|row| row.right > row.left) {
        match groups.last_mut() {
            Some(group)
                if group.last().is_some_and(|last| {
                    (last.bottom - row.top).abs() < 0.01 && last.left.max(row.left) < last.right.min(row.right)
                }) =>
            {
                group.push(row)
            }
            _ => groups.push(vec![row]),
        }
    }
    groups.iter().map(|group| polygon(group)).collect()
}

fn polygon(rows: &[Row]) -> Vec<(f32, f32)> {
    let first = rows[0];
    let last = rows[rows.len() - 1];
    let mut points = vec![(first.left, first.top), (first.right, first.top)];
    for pair in rows.windows(2) {
        points.push((pair[0].right, pair[0].bottom));
        points.push((pair[1].right, pair[0].bottom));
    }
    points.push((last.right, last.bottom));
    points.push((last.left, last.bottom));
    for pair in rows.windows(2).rev() {
        points.push((pair[1].left, pair[0].bottom));
        points.push((pair[0].left, pair[0].bottom));
    }
    simplify(points)
}

/// Drops repeated and collinear points, around the closed polygon.
fn simplify(mut points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let same = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
    points.dedup_by(|b, a| same(*a, *b));
    while points.len() > 1 && same(points[0], points[points.len() - 1]) {
        points.pop();
    }
    loop {
        let n = points.len();
        if n < 3 {
            return points;
        }
        let collinear = (0..n).find(|&i| {
            let (p, c, q) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
            ((c.0 - p.0) * (q.1 - c.1) - (c.1 - p.1) * (q.0 - c.0)).abs() < 0.01
        });
        match collinear {
            Some(i) => {
                points.remove(i);
            }
            None => return points,
        }
    }
}

/// The corners of `polygon` rounded with `radius`, each limited to half its shorter edge: the
/// path as points for `move_to`, then (`to`, `control`) pairs for straight edges followed by
/// quadratic corners (`BackgroundOutline.CornerPiece`).
pub fn rounded(polygon: &[(f32, f32)], radius: f32) -> Vec<Segment> {
    let n = polygon.len();
    let mut segments = Vec::with_capacity(n * 2 + 1);
    for i in 0..=n {
        let c = polygon[i % n];
        let p = polygon[(i + n - 1) % n];
        let q = polygon[(i + 1) % n];
        let (len_in, len_out) = (distance(p, c), distance(c, q));
        let r = radius.min(len_in / 2.).min(len_out / 2.);
        let into = along(c, p, r);
        let out = along(c, q, r);
        if i == 0 {
            segments.push(Segment::Move(out));
        } else {
            segments.push(Segment::Line(into));
            segments.push(Segment::Quad { to: out, control: c });
        }
    }
    segments
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move((f32, f32)),
    Line((f32, f32)),
    Quad { to: (f32, f32), control: (f32, f32) },
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// The point `length` from `from` toward `to`.
fn along(from: (f32, f32), to: (f32, f32), length: f32) -> (f32, f32) {
    let d = distance(from, to);
    if d == 0. {
        return from;
    }
    (from.0 + (to.0 - from.0) * length / d, from.1 + (to.1 - from.1) * length / d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(top: f32, left: f32, right: f32) -> Row {
        Row { top, bottom: top + 22., left, right }
    }

    #[test]
    fn rows_that_do_not_overlap_are_separate_shapes() {
        // `hello world` from column 4 with its break, an empty line's stub, then `abc`.
        let rows = [row(0., 31., 94.), row(22., 0., 8.), row(44., 0., 23.)];
        let shapes = shapes(&rows);
        assert_eq!(shapes.len(), 2);
        assert_eq!(shapes[0], vec![(31., 0.), (94., 0.), (94., 22.), (31., 22.)]);
        assert_eq!(
            shapes[1],
            vec![(0., 22.), (8., 22.), (8., 44.), (23., 44.), (23., 66.), (0., 66.)]
        );
    }

    #[test]
    fn equal_edges_merge_without_corners() {
        let shapes = shapes(&[row(0., 0., 50.), row(22., 0., 50.)]);
        assert_eq!(shapes, vec![vec![(0., 0.), (50., 0.), (50., 44.), (0., 44.)]]);
    }

    #[test]
    fn corner_radius_is_limited_by_short_edges() {
        let path = rounded(&[(0., 0.), (4., 0.), (4., 22.), (0., 22.)], corner_radius(22.));
        // The 4px edge limits the radius to 2.
        assert_eq!(path[0], Segment::Move((2., 0.)));
    }
}
