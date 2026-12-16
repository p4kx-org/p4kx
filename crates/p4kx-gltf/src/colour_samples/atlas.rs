// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_model::Material;

use crate::instance::Instance;
use crate::layer_plan::preview_layers;
use crate::layout::{Layout, PrimitiveColour};
use crate::material_alpha::alpha_of;
use crate::materials::Slot;
use crate::shading::preview;
use crate::texture_loader::TextureLoader;
use gltf_json::material::AlphaMode;

#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Source {
    Direct(String),
    Layered(String),
}

/// Identifies an atlas whose separate UV islands require independent colour samples.
#[must_use]
pub fn is_colour_atlas(path: &str) -> bool {
    path.split(['/', '\\', '_', '-', '.'])
        .any(|token| token.eq_ignore_ascii_case("atlas"))
}

/// Returns the atlas path when one opaque primary layer supplies its unmodified diffuse map.
#[must_use]
pub fn primary_colour_atlas(material: &Material) -> Option<String> {
    match primary(material)? {
        Source::Direct(path) => Some(path),
        Source::Layered(_) => None,
    }
}

/// Returns whether a blended base image needs separate colour samples per UV island.
#[must_use]
pub fn uses_layered_colour_atlas(material: &Material) -> bool {
    matches!(primary(material), Some(Source::Layered(_)))
}

pub(super) fn primary(material: &Material) -> Option<Source> {
    let source = material.layers.first()?;
    let surface = source.surface.as_ref()?;
    if !surface
        .textures
        .iter()
        .any(|map| map.map == p4kx_model::DIFFUSE_SLOT && is_colour_atlas(&map.file))
        || !surface.is_layer_shader()
        || !material.shader.eq_ignore_ascii_case("HardSurface")
        || !source.attribute("Name")?.eq_ignore_ascii_case("Primary")
        || !material.textures.is_empty()
        || !preview::white(source.tint())
        || preview::has_paint(source)
        || material.alpha_test > 0.0
        || !matches!(alpha_of(material).0, AlphaMode::Opaque)
        || material.stencil().is_some()
        || material
            .string_gen_mask
            .split('%')
            .any(|flag| matches!(flag, "STENCIL_MAP" | "MACRO_AO_MAP"))
    {
        return None;
    }
    let plan = preview_layers(material)?;
    let tile = plan.layers.first()?;
    let (image, scale) = tile.diffuse.as_ref()?;
    if tile.at != 0
        || !is_colour_atlas(&image.path)
        || !scale.iter().all(|v| v.to_bits() == 1.0_f32.to_bits())
        || !preview::white(tile.colour)
        || !preview::white(preview::preview_base(material, false).0)
        || plan.mask.is_some()
        || !plan.refused.is_empty()
    {
        return None;
    }
    if plan.layers.len() == 1 && tile.specular_map.is_none() {
        return Some(Source::Direct(image.path.clone()));
    }
    if plan
        .layers
        .iter()
        .any(|layer| material.layers.get(layer.at).is_none_or(preview::has_paint))
    {
        return None;
    }
    Some(Source::Layered(plan.fingerprint(false)))
}

pub(super) fn sample(
    paths: &BTreeMap<(usize, Slot), (Source, &Material)>,
    loader: &dyn TextureLoader,
    layout: &mut Layout<'_>,
    instances: &[Instance<'_>],
) {
    if paths.is_empty() {
        return;
    }
    let mut groups = BTreeMap::new();
    for mesh in &mut layout.meshes {
        let Some(instance) = instances.get(mesh.part) else {
            continue;
        };
        let Some(source) = instance.lod.and_then(|lod| lod.meshes.get(mesh.model_mesh)) else {
            continue;
        };
        for primitive in mesh
            .primitives
            .iter_mut()
            .filter(|primitive| primitive.primary_uvs)
        {
            let Some(slot) = instance.plan.slot(primitive.material_id) else {
                continue;
            };
            let Some((path, material)) = paths.get(&(mesh.part, slot)) else {
                continue;
            };
            let Some(indices) = source
                .submeshes
                .get(primitive.model_submesh)
                .and_then(|submesh| source.submesh_indices(submesh))
            else {
                continue;
            };
            groups
                .entry(path)
                .or_insert_with(|| (*material, Vec::new()))
                .1
                .push((source, indices, primitive));
        }
    }
    for (path, (material, regions)) in groups {
        let image = match path {
            Source::Direct(path) => super::load_colour(loader, path, crate::ATLAS_MIP),
            Source::Layered(_) => crate::layered_base_texture(material, loader, crate::ATLAS_MIP),
        };
        let Some(image) = image else {
            continue;
        };
        for (mesh, indices, primitive) in regions {
            primitive.flat_colour = crate::atlas_colour(&image, indices, |vertex| {
                let v = vertex as usize;
                Some((*mesh.positions.get(v)?, *mesh.uvs.get(v)?))
            })
            .map_or(PrimitiveColour::Material, |rgb| {
                PrimitiveColour::Atlas(rgb.map(f32::to_bits))
            });
        }
    }
}
