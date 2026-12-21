// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Solid-view sampling of the actual indexed primitives, in mesh-local metres.

use std::collections::BTreeMap;

use gltf_json::Root;
use p4kx_model::{Material, MaterialStatus, Model};

use crate::GlbOptions;
use crate::materials::{MaterialPlan, Slot};

use crate::block_data::BlockData;
use crate::layout::{Layout, MeshLayout, Rigging};
use crate::material_index::MaterialIndex;

const STRATA: u32 = 128;
const MAX_SAMPLES: usize = 65536;

/// A representative triangle with the area it represents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceSample {
    /// UV centre in Blender's bottom-up convention.
    pub uv: Option<[f64; 2]>,
    /// Mean linear red of the three vertex colours.
    pub red: Option<f64>,
    /// Surface area in square metres.
    pub area: f64,
}

/// All primitives assigned to a single GLB material.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotSamples {
    /// Ordinal in the emitted material list.
    pub index: usize,
    /// Number of primitives contributing the slot.
    pub primitives: usize,
    /// Linear base colour and opacity written to the GLB.
    pub factor: [f32; 4],
    /// Local area-weighted colour over every triangle, for glass.
    pub glass: Option<[f64; 4]>,
    /// Representative centres grouped by Blender mesh.
    pub faces: Vec<FaceSample>,
}

#[derive(Default)]
struct Group {
    primitives: usize,
    tint: [f64; 4],
    area: f64,
    incomplete: bool,
    faces: Vec<FaceSample>,
}

struct Geometry<'a> {
    positions: &'a [[f32; 3]],
    uv: Option<&'a [[f32; 2]]>,
    colours: Option<&'a [[u8; 4]]>,
}

fn geometry<'a>(layout: &Layout<'a>, mesh: &MeshLayout) -> Option<Geometry<'a>> {
    let get = |at| {
        layout
            .blocks
            .get(at)
            .map(|block: &crate::layout::Block<'_>| block.data)
    };
    let BlockData::Positions(positions) = get(mesh.positions)? else {
        return None;
    };
    let uv = match mesh.uvs.and_then(get) {
        Some(BlockData::Uvs(values)) => Some(values),
        _ => None,
    };
    let colours = match mesh.colours.and_then(get) {
        Some(BlockData::Colours(values)) => Some(values),
        _ => None,
    };
    Some(Geometry {
        positions,
        uv,
        colours,
    })
}

#[expect(
    clippy::suboptimal_flops,
    reason = "match separate f32 products in polygon areas"
)]
fn area([origin, second, third]: [[f32; 3]; 3]) -> f64 {
    let delta = |[x, y, z]: [f32; 3]| [x - origin[0], y - origin[1], z - origin[2]];
    let [dx, dy, dz] = delta(second);
    let [ex, ey, ez] = delta(third);
    let cross = [dy * ez - dz * ey, dz * ex - dx * ez, dx * ey - dy * ex];
    f64::from(cross.iter().map(|n| n * n).sum::<f32>().sqrt() * 0.5)
}

fn triangle<T: Copy>(values: &[T], indices: [usize; 3]) -> Option<[T; 3]> {
    let [a, b, c] = indices;
    Some([*values.get(a)?, *values.get(b)?, *values.get(c)?])
}

impl Geometry<'_> {
    fn sample(&self, indices: [usize; 3], weight: f64) -> Option<FaceSample> {
        let uv = self
            .uv
            .and_then(|values| triangle(values, indices))
            .map(|corners| {
                let [mut x, mut y] = [0.0; 2];
                for [u, v] in corners {
                    x += f64::from(u);
                    y += f64::from(1.0_f32 - v);
                }
                [x / 3.0, y / 3.0]
            });
        let red = self
            .colours
            .and_then(|values| triangle(values, indices))
            .map(|corners| corners.iter().map(|p| f64::from(p[0])).sum::<f64>() / (3.0 * 255.0));
        weight.is_finite().then_some(FaceSample {
            uv,
            red,
            area: weight,
        })
    }

    fn observe(&self, indices: [usize; 3], slot: &mut Group) -> Option<f64> {
        let weight = area(triangle(self.positions, indices)?);
        if weight.is_finite() && weight > 0.0 {
            slot.area += weight;
            if let Some(colours) = self.colours {
                for pixel in triangle(colours, indices)? {
                    for (total, byte) in slot.tint.iter_mut().zip(pixel) {
                        *total += f64::from(byte) * weight / (3.0 * 255.0);
                    }
                }
            } else {
                slot.incomplete = true;
            }
            return Some(weight);
        }
        Some(0.0)
    }
}

fn fraction(i: u32) -> f64 {
    let bits = STRATA.ilog2();
    let reversed = (!i).reverse_bits() >> (u32::BITS - bits);
    let count = f64::from(STRATA);
    (f64::from(i) + (f64::from(reversed) + 0.5) / count) / count
}

struct Part<'a> {
    geometry: Geometry<'a>,
    indices: &'a [u32],
}

fn representatives(parts: &[Part<'_>], slot: &mut Group) -> Option<()> {
    let mut total = 0.0;
    let first = slot.faces.len();
    let mut count = 0;
    for part in parts {
        for &face in part.indices.as_chunks::<3>().0 {
            let indices = face.map(|v| v as usize);
            let weight = part.geometry.observe(indices, slot)?;
            if weight > 0.0 {
                total += weight;
                count += 1;
                if count <= STRATA {
                    slot.faces.push(part.geometry.sample(indices, weight)?);
                }
            }
        }
    }
    if count <= STRATA {
        return Some(());
    }
    slot.faces.truncate(first);
    // A second linear pass avoids a cumulative-area array proportional to the mesh.
    let mut next = 0;
    let mut cumulative = 0.0;
    for part in parts {
        for &face in part.indices.as_chunks::<3>().0 {
            let indices = face.map(|v| v as usize);
            let weight = area(triangle(part.geometry.positions, indices)?);
            if !weight.is_finite() || weight <= 0.0 {
                continue;
            }
            cumulative += weight;
            let start = next;
            while next < STRATA && cumulative > total * fraction(next) {
                next += 1;
            }
            if next != start {
                slot.faces.push(
                    part.geometry
                        .sample(indices, total * f64::from(next - start) / f64::from(STRATA))?,
                );
            }
        }
    }
    Some(())
}

fn groups(
    layout: &Layout<'_>,
    mut binding: impl FnMut(usize, usize, u16) -> Option<usize>,
) -> Option<BTreeMap<usize, Group>> {
    let mut groups = BTreeMap::<usize, Group>::new();
    let mut remaining = MAX_SAMPLES;
    for (m, mesh) in layout.meshes.iter().enumerate() {
        let mut parts = BTreeMap::<usize, Vec<Part<'_>>>::new();
        for (p, primitive) in mesh.primitives.iter().enumerate() {
            let Some(index) = binding(m, p, primitive.material_id) else {
                continue;
            };
            let mut geometry = geometry(layout, mesh)?;
            if !primitive.primary_uvs {
                geometry.uv = None;
            }
            if !primitive.colours {
                geometry.colours = None;
            }
            let (BlockData::Short(indices) | BlockData::Wide(indices)) =
                layout.blocks.get(primitive.indices)?.data
            else {
                return None;
            };
            parts
                .entry(index)
                .or_default()
                .push(Part { geometry, indices });
        }
        for (index, group) in parts {
            let slot = groups.entry(index).or_default();
            slot.primitives += group.len();
            let before = slot.faces.len();
            representatives(&group, slot)?;
            remaining = remaining.checked_sub(slot.faces.len() - before)?;
        }
    }
    Some(groups)
}

/// Plans exact texture lookups by library slot before the package images are written.
pub fn plan_viewport_uvs(
    model: &Model,
    materials: &MaterialStatus,
    fallback: Option<&Material>,
    options: &GlbOptions,
    mut visit: impl FnMut(usize, &[FaceSample]),
) {
    let Some(lod) = model.nearest_lod(options.lod) else {
        return;
    };
    let plan = MaterialPlan::with_fallback(materials.library(), lod, fallback, None);
    let mut layout = Layout::new();
    layout.add_part(0, lod, options, &plan, Rigging::default());
    let slots = groups(&layout, |_, _, id| match plan.slot(id)? {
        Slot::Library(index) => Some(index),
        Slot::Default => None,
    });
    for (slot, group) in slots.unwrap_or_default() {
        visit(slot, &group.faces);
    }
}

pub(crate) fn collect(
    root: &Root,
    layout: &Layout<'_>,
    materials: &MaterialIndex,
) -> Vec<SlotSamples> {
    if layout.meshes.len() != root.meshes.len()
        || layout
            .meshes
            .iter()
            .zip(&root.meshes)
            .any(|(m, g)| m.primitives.len() != g.primitives.len())
    {
        return Vec::new();
    }
    groups(layout, |m, p, _| {
        let index = root.meshes.get(m)?.primitives.get(p)?.material?.value();
        materials.authored(index).then_some(index)
    })
    .unwrap_or_default()
    .into_iter()
    .filter_map(|(index, group)| {
        let material = root.materials.get(index)?;
        if group.area <= 0.0 || !group.area.is_finite() {
            return None;
        }
        Some(SlotSamples {
            index,
            primitives: group.primitives,
            factor: material.pbr_metallic_roughness.base_color_factor.0,
            glass: (!group.incomplete).then(|| group.tint.map(|value| value / group.area)),
            faces: group.faces,
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{Geometry, Group, Part, fraction, representatives};

    #[test]
    fn strata_reverse_offset_bits_and_preserve_local_area() -> Result<(), &'static str> {
        assert_eq!(fraction(0), 127.5 / 16384.0);
        assert_eq!(fraction(1), 191.5 / 16384.0);
        assert_eq!(fraction(127), (127.0 + 0.5 / 128.0) / 128.0);
        let geometry = Geometry {
            positions: &[[0.; 3], [2., 0., 0.], [0., 1., 0.]],
            uv: None,
            colours: None,
        };
        let indices = [0, 1, 2].repeat(256);
        let part = Part {
            geometry,
            indices: &indices,
        };
        let mut group = Group::default();
        representatives(&[part], &mut group).ok_or("sampling failed")?;
        assert_eq!(group.faces.len(), 128);
        assert!(
            group
                .faces
                .iter()
                .all(|face| (face.area - 2.0).abs() < f64::EPSILON
                    && face.uv.is_none()
                    && face.red.is_none())
        );
        assert!(group.incomplete);
        Ok(())
    }

    #[test]
    fn degenerate_faces_do_not_tint_glass_or_bias_the_uv_centre() -> Result<(), &'static str> {
        let geometry = Geometry {
            positions: &[[0.; 3], [2., 0., 0.], [0., 2., 0.]],
            uv: Some(&[[0., 0.], [0.5, 0.], [1., 0.75]]),
            colours: Some(&[[255, 0, 0, 255], [0, 255, 0, 0], [0, 0, 255, 0]]),
        };
        let part = Part {
            geometry,
            indices: &[0, 0, 1, 0, 1, 2],
        };
        let mut group = Group::default();
        representatives(&[part], &mut group).ok_or("sampling failed")?;
        let [face] = group.faces.as_slice() else {
            return Err("one finite face");
        };
        assert_eq!(face.uv, Some([0.5, 0.75]));
        assert_eq!(face.red, Some(1. / 3.));
        assert_eq!(group.tint, [2. / 3.; 4]);
        Ok(())
    }
}
