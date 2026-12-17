// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Rasterizes oriented triangles into the two opposing depth buffers.

use super::{Depth, Faces, Point};
use std::ops::Range;

fn extent(line: &[f64], [a, b, c]: Point) -> Range<usize> {
    let low = a.min(b).min(c);
    let high = a.max(b).max(c);
    line.partition_point(|&p| p < low)..line.partition_point(|&p| p <= high)
}

pub(super) fn rasterize(
    faces: Faces,
    plane: &mut [Depth],
    x: &[f64],
    y: &[f64],
    [[ax, ay, az], [bx, by, bz], [cx, cy, cz]]: [Point; 3],
) {
    let (ux, uy) = (bx - ax, by - ay);
    let (vx, vy) = (cx - ax, cy - ay);
    let area = ux.mul_add(vy, -uy * vx);
    if area.abs() <= f64::EPSILON * ux.abs().mul_add(vy.abs(), uy.abs() * vx.abs()) {
        return;
    }
    let columns = extent(x, [ax, bx, cx]);
    if columns.is_empty() {
        return;
    }
    let rows = extent(y, [ay, by, cy]);
    let samples = y
        .iter()
        .zip(plane.chunks_exact_mut(x.len()))
        .skip(rows.start)
        .take(rows.len());
    for (&py, row) in samples {
        let dy = py - ay;
        let pixels = x.iter().zip(row).skip(columns.start).take(columns.len());
        for (&px, [front, back]) in pixels {
            let dx = px - ax;
            let u = dx.mul_add(vy, -dy * vx) / area;
            let v = ux.mul_add(dy, -uy * dx) / area;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                let depth = u.mul_add(bz - az, v.mul_add(cz - az, az));
                // The cyclic projections preserve winding. A positive area faces the high end of the axis.
                if faces == Faces::Both || area > 0.0 {
                    *front = front.max(depth);
                }
                if faces == Faces::Both || area < 0.0 {
                    *back = back.max(-depth);
                }
            }
        }
    }
}
