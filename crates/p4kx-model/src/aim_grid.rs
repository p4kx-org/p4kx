// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::f32::consts::{FRAC_PI_2, FRAC_PI_8, PI};

const COLUMNS: usize = 17;
const ROWS: usize = 9;
pub(crate) const MAX_POSES: usize = 21;
const CELL_BYTES: usize = 12;
const SCALE: f32 = 8192.0;
const EDGE: f32 = 0.01;

/// A direction relative to neutral aim, in degrees, positive left and down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AimDirection {
    yaw: f32,
    pitch: f32,
}

impl AimDirection {
    /// Accepts yaw in −180..=180 and pitch in −90..=90.
    #[must_use]
    pub fn new(yaw: f32, pitch: f32) -> Option<Self> {
        ((-180.0..=180.0).contains(&yaw) && (-90.0..=90.0).contains(&pitch))
            .then_some(Self { yaw, pitch })
    }

    /// Returns horizontal and vertical angles in degrees.
    #[must_use]
    pub const fn degrees(self) -> [f32; 2] {
        [self.yaw, self.pitch]
    }
}

#[derive(Debug)]
pub(crate) struct Grid(Vec<Cell>);

#[derive(Debug)]
struct Cell {
    indices: [u8; 4],
    weights: [f32; 4],
}

impl Cell {
    fn read(bytes: &[u8; CELL_BYTES], count: usize) -> Option<Self> {
        let (indices, weights) = bytes.split_first_chunk::<4>()?;
        if indices.iter().any(|&i| usize::from(i) >= count) {
            return None;
        }
        let packed: &[[u8; 2]; 4] = weights.as_chunks::<2>().0.try_into().ok()?;
        let weights = packed.map(|pair| f32::from(i16::from_le_bytes(pair)) / SCALE);
        ((weights.iter().sum::<f32>() - 1.0).abs() < 0.001).then_some(Self {
            indices: *indices,
            weights,
        })
    }
}

impl Grid {
    pub(crate) fn read(bytes: &[u8], count: usize) -> Option<Self> {
        if bytes.len() != ROWS * COLUMNS * CELL_BYTES {
            return None;
        }
        bytes
            .as_chunks::<CELL_BYTES>()
            .0
            .iter()
            .map(|cell| Cell::read(cell, count))
            .collect::<Option<_>>()
            .map(Self)
    }

    pub(crate) fn weights(
        &self,
        direction: AimDirection,
        count: usize,
    ) -> Option<[f32; MAX_POSES]> {
        let (x, u) = coordinate(direction.yaw, PI);
        let (y, v) = coordinate(direction.pitch, FRAC_PI_2);
        let mut weights = [0.0; MAX_POSES];
        let slots = weights.get_mut(..count)?;
        for (row, vertical) in [(y, 1.0 - v), (y + 1, v)] {
            for (column, horizontal) in [(x, 1.0 - u), (x + 1, u)] {
                let cell = self.0.get(row * COLUMNS + column)?;
                for (index, weight) in cell.indices.into_iter().zip(cell.weights) {
                    let slot = slots.get_mut(usize::from(index))?;
                    *slot = (vertical * horizontal).mul_add(weight, *slot);
                }
            }
        }
        Some(weights)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the clamped grid coordinate has a nonnegative integral part below 16"
)]
fn coordinate(angle: f32, limit: f32) -> (usize, f32) {
    // Stay inside the final cell so its right and bottom neighbours exist.
    let radians = angle.to_radians().clamp(-limit + EDGE, limit - EDGE);
    let value = (radians + limit) / FRAC_PI_8;
    (value.trunc() as usize, value.fract())
}
