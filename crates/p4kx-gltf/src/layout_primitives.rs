// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::LazyCell;

use p4kx_model::{Material, Mesh, STENCIL_SLOT, Submesh};

use super::{Layout, PrimitiveColour, PrimitiveLayout};
use crate::block_data::BlockData;
use crate::glb_options::{ColourSampling, GlbOptions, MaterialMode, VertexColours};
use crate::layer_fallback;
use crate::materials::MaterialPlan;
use crate::texture_roles;

pub(super) struct DrawableSubmesh<'m> {
    ordinal: usize,
    source: &'m Submesh,
    indices: &'m [u32],
    flat_colour: PrimitiveColour,
    pub(super) colours: bool,
    pub(super) stencil_uvs: bool,
}

fn flat_colour(
    material: &Material,
    mesh: &Mesh,
    indices: &[u32],
    options: &GlbOptions,
) -> PrimitiveColour {
    if options.vertex_colours != VertexColours::Tints
        || options.sampling == ColourSampling::MissingSlots
        || material.layers.len() != 2
    {
        return PrimitiveColour::Material;
    }
    layer_fallback::VertexWear::from_indices(mesh, indices)
        .paint(material)
        .map_or(PrimitiveColour::Material, |paint| match options.materials {
            MaterialMode::Colours => PrimitiveColour::Intact {
                colour: paint.colour.map(f32::to_bits),
                roughness: paint.roughness.to_bits(),
            },
            MaterialMode::Textures => PrimitiveColour::Unworn,
        })
}

fn requests_stencil_uvs(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("HardSurface")
        && material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "STENCIL_MAP")
        && material
            .public_params
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("UseUV2ForStencil"))
            .and_then(|(_, value)| value.trim().parse::<f32>().ok())
            .is_some_and(|value| value.is_finite() && value > 0.0)
        && material.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(STENCIL_SLOT)
                && texture_roles::canonical(&slot.file).is_some()
        })
}

fn stencil_coordinates(mesh: &Mesh) -> Option<&[[f32; 2]]> {
    let second = mesh.second_uvs.as_deref()?;
    // The decoder substitutes zero for invalid UVs and counts the repaired vertices.
    (mesh.non_finite_uvs == 0
        && mesh.uvs.len() == mesh.positions.len()
        && second.len() == mesh.positions.len()
        && second.iter().flatten().all(|value| value.is_finite()))
    .then_some(second)
}

#[expect(
    clippy::float_cmp,
    reason = "any distinct finite sample in the authored UV stream makes it non-constant"
)]
fn varies_on(uvs: &[[f32; 2]], indices: &[u32]) -> bool {
    let mut samples = indices.iter().filter_map(|&index| uvs.get(index as usize));
    samples
        .next()
        .is_some_and(|first| samples.any(|sample| sample != first))
}

impl<'m> Layout<'m> {
    pub(super) fn drawable_submeshes(
        &mut self,
        mesh: &'m Mesh,
        materials: &MaterialPlan<'_>,
        options: &GlbOptions,
    ) -> Vec<DrawableSubmesh<'m>> {
        let mut drawn = Vec::new();
        let second = LazyCell::new(|| stencil_coordinates(mesh));
        for (ordinal, submesh) in mesh.submeshes.iter().enumerate() {
            let Some(indices) = mesh.submesh_indices(submesh) else {
                continue;
            };
            let Some(slot) = materials.slot(submesh.material_id) else {
                self.hidden_primitives += 1;
                continue;
            };
            let material = materials.material(slot);
            drawn.push(DrawableSubmesh {
                ordinal,
                source: submesh,
                indices,
                flat_colour: flat_colour(material, mesh, indices, options),
                colours: options.vertex_colours.admits(material),
                stencil_uvs: options.stencil_uvs
                    && mesh.second_uvs.is_some()
                    && requests_stencil_uvs(material)
                    && second.is_some_and(|uvs| varies_on(uvs, indices)),
            });
        }
        drawn
    }

    pub(super) fn plan_primitives(
        &mut self,
        primitives: &[DrawableSubmesh<'m>],
        vertices: usize,
    ) -> Vec<PrimitiveLayout> {
        let short = u16::try_from(vertices).is_ok();
        primitives
            .iter()
            .map(|drawn| PrimitiveLayout {
                indices: self.push(if short {
                    BlockData::Short(drawn.indices)
                } else {
                    BlockData::Wide(drawn.indices)
                }),
                material_id: drawn.source.material_id,
                model_submesh: drawn.ordinal,
                flat_colour: drawn.flat_colour,
                colours: drawn.colours,
                stencil_uvs: drawn.stencil_uvs,
            })
            .collect()
    }
}
