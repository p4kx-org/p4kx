// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Assembly, RoomLight};

use super::pieces::Piece;
use super::{AssemblyPieceSource, PartDraw};
use crate::camera::{cross, dot};
use crate::scene::Rows;

/// Rectangle centre/range, radiance, two half axes, then fill centre/range and radiance.
pub(crate) type Lighting = [[f32; 4]; 6];

// Bound the search even for rooms with many coincident lights.
const NEIGHBOURS: usize = 256;

struct Emitter {
    centre: [f32; 3],
    range: f32,
    colour: [f32; 3],
    axes: Option<[[f32; 3]; 2]>,
}

fn half_axis(rows: &Rows, column: usize, length: f32) -> [f32; 3] {
    rows.map(|row| row.get(column).copied().unwrap_or_default() * length * 0.5)
}

const fn packed([x, y, z]: [f32; 3], value: f32) -> [f32; 4] {
    [x, y, z, value]
}

fn select(draw: &PartDraw, lights: &[Emitter]) -> Lighting {
    let mut result = Lighting::default();
    let mut panel = 0.0;
    let mut fill = 0.0;
    let mid = lights.partition_point(|light| light.centre[0] < draw.centre[0]);
    for light in lights
        .get(mid.saturating_sub(NEIGHBOURS)..(mid + NEIGHBOURS).min(lights.len()))
        .unwrap_or_default()
    {
        let [x, y, z] = draw.centre;
        let [cx, cy, cz] = light.centre;
        let offset = [x - cx, y - cy, z - cz];
        let distance = dot(offset, offset).sqrt();
        let extent = if let Some([width, height]) = light.axes {
            let axis = cross(width, height);
            let length = dot(axis, axis).sqrt();
            if length == 0.0 || dot(axis, offset) < -draw.radius * length {
                continue;
            }
            (dot(width, width) + dot(height, height)).sqrt()
        } else {
            0.0
        };
        if distance >= light.range + draw.radius + extent {
            continue;
        }
        let power = light.colour.into_iter().fold(0.0_f32, f32::max);
        let ratio = distance / light.range;
        let score = power / ratio.mul_add(ratio, 1.0);
        if let Some([width, height]) = light.axes {
            if score > panel {
                panel = score;
                result[0] = packed(light.centre, light.range);
                result[1] = packed(light.colour, 0.0);
                result[2] = packed(width, 0.0);
                result[3] = packed(height, 0.0);
            }
        } else if score > fill {
            fill = score;
            result[4] = packed(light.centre, light.range);
            result[5] = packed(light.colour, 0.0);
        }
    }
    result
}

/// Pairs each interior instance with the strongest nearby panel and fill from its container.
pub(super) fn assign(assembly: &Assembly, pieces: &[Piece<'_>], draws: &mut [PartDraw]) {
    let Some(interior) = assembly.interior() else {
        return;
    };
    let mut rooms: Vec<Vec<Emitter>> = (0..interior.containers().len())
        .map(|_| Vec::new())
        .collect();
    for piece in pieces {
        let AssemblyPieceSource::Interior { container, part } = piece.source else {
            continue;
        };
        let Some(source) = interior
            .containers()
            .get(container)
            .and_then(|room| room.interior().parts().get(part))
        else {
            continue;
        };
        let Some(shape) = source.room_light() else {
            continue;
        };
        let Some(light) = source.scene_light() else {
            continue;
        };
        let Some(range) = light.range else { continue };
        if light.intensity <= 0.0 || !piece.world.iter().flatten().all(|n| n.is_finite()) {
            continue;
        }
        let axes = match shape {
            RoomLight::Ambient => None,
            RoomLight::Planar {
                size: [width, height],
            } => Some([
                half_axis(&piece.world, 1, width),
                half_axis(&piece.world, 2, height),
            ]),
        };
        if let Some(room) = rooms.get_mut(container) {
            room.push(Emitter {
                centre: piece.world.map(|row| row[3]),
                range,
                colour: light.colour.map(|channel| channel * light.intensity),
                axes,
            });
        }
    }
    for room in &mut rooms {
        room.sort_by(|a, b| a.centre[0].total_cmp(&b.centre[0]));
    }
    for draw in draws {
        if let Some(AssemblyPieceSource::Interior { container, .. }) =
            pieces.get(draw.part).map(|p| p.source)
            && let Some(lights) = rooms.get(container)
            && !lights.is_empty()
        {
            draw.lighting = select(draw, lights);
        }
    }
}
