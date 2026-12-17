// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Model, Transform};

use crate::entity_interior::lookup;
use crate::placement::{self, NodePlacement};

/// The model node used to anchor a vehicle room.
#[derive(Clone, Copy)]
pub struct RoomModelHelper(NodePlacement);

impl RoomModelHelper {
    /// Selects the first matching model node in decoded order, ignoring ASCII case.
    #[must_use]
    pub fn find(model: &Model, name: &str) -> Option<Self> {
        placement::node_placement(model, name).map(Self)
    }

    /// Returns the selected model node ordinal.
    #[must_use]
    pub const fn node(self) -> usize {
        self.0.node
    }

    /// Returns the helper transform in the owning model frame.
    #[must_use]
    pub const fn transform(self) -> Transform {
        self.0.transform
    }

    /// Returns whether placement requires reading the authored room offset.
    #[must_use]
    pub fn uses_offset(self) -> bool {
        lookup::near(self.transform().translation(), [0.0; 3])
    }

    /// Places a room, counting a rotation repeated in the same frame only once.
    #[must_use]
    pub fn place_offset(self, offset: Transform) -> Transform {
        let anchor = self.transform();
        if !self.uses_offset() || repeats_rotation(&anchor, &offset) {
            anchor
        } else {
            anchor.then(&offset)
        }
    }
}

fn repeats_rotation(anchor: &Transform, offset: &Transform) -> bool {
    // Chained model nodes and the authored Euler angles round independently.
    const FRAME_TOLERANCE: f32 = 1e-5;
    let same_frame = anchor
        .rows
        .iter()
        .flatten()
        .zip(offset.rows.iter().flatten())
        .all(|(a, b)| (a - b).abs() <= FRAME_TOLERANCE);
    same_frame
        && offset
            .rows
            .iter()
            .zip(Transform::IDENTITY.rows)
            .any(|(row, identity)| {
                row.iter()
                    .zip(identity)
                    .take(3)
                    .any(|(a, b)| (a - b).abs() > FRAME_TOLERANCE)
            })
}
