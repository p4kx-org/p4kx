// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Bounded local Z-up positions for verified source helper slots.

use std::io::{self, Write};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use flate2::{Compression, write::ZlibEncoder};
use schemars::JsonSchema;
use serde::Serialize;

use crate::collision_helper_document::{Affine, CollisionDisposition, CollisionHelpers};

const IDENTITY: Affine = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];
const MAX_RAW: usize = 4 * 1024 * 1024;
const MAX_PAYLOAD: usize = 1024 * 1024;
const MAX_SLOTS: usize = 4096;

#[derive(Serialize, JsonSchema)]
pub(crate) struct Collision {
    sha256: String,
    slots: Vec<Local>,
}

#[derive(Serialize, JsonSchema)]
struct Local {
    model: usize,
    chunk: usize,
    slot: usize,
    packed_key: u32,
    count: usize,
    positions: Option<String>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Blender stores local coordinates as binary32"
)]
fn transform(frame: Affine, [x, y, z]: [f32; 3]) -> [f32; 3] {
    frame.map(|row| {
        let [sx, sy, sz, translation] = row.map(f64::from);
        let xy = sx.mul_add(f64::from(x), sy * f64::from(y));
        (sz.mul_add(f64::from(z), xy) + translation) as f32
    })
}

fn encode(frame: Affine, points: &[[f32; 3]]) -> io::Result<Option<String>> {
    let mut raw = Vec::with_capacity(points.len() * 12);
    for &point in points {
        for coord in transform(frame, point) {
            if !coord.is_finite() {
                return Ok(None);
            }
            raw.extend(coord.to_le_bytes());
        }
    }
    let mut output = ZlibEncoder::new(Vec::new(), Compression::fast());
    output.write_all(&raw)?;
    Ok(Some(STANDARD.encode(output.finish()?)))
}

pub(crate) fn build(
    helpers: &CollisionHelpers,
    sha256: &str,
    bytes: u64,
) -> io::Result<Option<Collision>> {
    let mut slots = Vec::new();
    let mut raw = MAX_RAW;
    let mut budget = MAX_PAYLOAD.min(usize::try_from(bytes / 8).unwrap_or(usize::MAX));
    for (model, source) in helpers.models.iter().enumerate() {
        for item in &source.slots {
            if slots.len() == MAX_SLOTS {
                break;
            }
            let (CollisionDisposition::Ready, Some(mesh), Some(&frame), Some(&packed_key)) = (
                &item.disposition,
                item.geometry.value(),
                item.frame.value(),
                item.packed_key.value(),
            ) else {
                continue;
            };
            let points = &mesh.positions_z_up_metres;
            let positions = if frame == IDENTITY {
                None
            } else {
                let Some(left) = raw.checked_sub(points.len() * 12) else {
                    continue;
                };
                raw = left;
                let Some(encoded) = encode(frame, points)? else {
                    continue;
                };
                let Some(left) = budget.checked_sub(encoded.len()) else {
                    continue;
                };
                budget = left;
                Some(encoded)
            };
            slots.push(Local {
                model,
                chunk: item.chunk,
                slot: item.slot,
                packed_key,
                count: points.len(),
                positions,
            });
        }
    }
    Ok((!slots.is_empty()).then(|| Collision {
        sha256: sha256.to_owned(),
        slots,
    }))
}
