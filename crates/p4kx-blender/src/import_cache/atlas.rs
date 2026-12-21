// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Plan sparse atlas reads before the decoded mip is released.

use std::collections::{BTreeMap, HashMap, HashSet};

use p4kx_extraction::ArchiveDefaultMaterial;
use p4kx_gltf::{self, FaceSample, GlbOptions};

use super::recipe::{Coat, Map, Materials};
use crate::build;
use crate::collect::Collected;
use crate::items::Item;
use crate::mesh_options;
use crate::plan::MeshPlan;
use crate::png_samples::Uv;
use crate::texture_encoding::TextureMode;
use crate::textures;
use crate::{PackageResult, PackageWriteContext};

const MAX_REQUESTS: usize = 2 << 20;

/// Prefers straight colour over packed data when the same path has multiple renditions.
pub(crate) fn sample_sources(wanted: &[textures::Wanted]) -> HashSet<usize> {
    let mut selected = HashMap::new();
    for (index, texture) in wanted.iter().enumerate() {
        use TextureMode::{Colour, Data, Normal, Specular};
        if matches!(texture.mode, Normal { .. }) {
            continue;
        }
        let source = selected
            .entry(texture.path.to_ascii_lowercase())
            .or_insert((texture.mode, index));
        if matches!(
            (source.0, texture.mode),
            (Data, Colour | Specular) | (Specular, Colour)
        ) {
            *source = (texture.mode, index);
        }
    }
    selected.into_values().map(|(_, index)| index).collect()
}

#[derive(Default)]
pub(crate) struct Requests {
    by_texture: BTreeMap<String, Vec<Uv>>,
    left: usize,
}

impl Requests {
    pub(crate) fn sample_bytes(&self) -> usize {
        self.by_texture.values().map(Vec::len).sum::<usize>() * size_of::<(u32, [u8; 4])>()
    }

    pub(crate) fn take(&mut self, position: usize) -> Vec<Uv> {
        self.by_texture
            .remove(&textures::id_of(position))
            .unwrap_or_default()
    }

    fn coat(&mut self, coat: &Coat, faces: &[FaceSample]) {
        for slot in [&coat.diffuse, &coat.reflection, &coat.detail]
            .into_iter()
            .flatten()
        {
            self.map(slot, coat.repeat, faces);
        }
        if let Some(slot) = &coat.macro_map {
            self.map(slot, coat.macro_repeat, faces);
        }
    }

    fn map(&mut self, slot: &Map, repeat: f64, faces: &[FaceSample]) {
        if self.left < faces.len() {
            return;
        }
        let requests = self.by_texture.entry(slot.texture.clone()).or_default();
        let start = requests.len();
        requests.extend(faces.iter().filter_map(|face| slot.uv(face.uv?, repeat)));
        self.left -= requests.len() - start;
    }
}

pub(crate) fn plan(
    items: &[Item<'_>],
    meshes: &MeshPlan,
    collected: &Collected,
    fallback: Option<&ArchiveDefaultMaterial>,
    options: &GlbOptions,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Requests> {
    let mut requests = Requests {
        by_texture: BTreeMap::new(),
        left: MAX_REQUESTS,
    };
    if collected.wanted.is_empty() {
        return Ok(requests);
    }
    let descriptions = build::materials(collected, |index| Some(textures::id_of(index)));
    let palettes = build::palettes(collected);
    let materials = Materials::new(&descriptions, &palettes);
    let options = mesh_options::package_mesh_options(options)
        .with_package_previews()
        .with_stencil_uvs();
    for (index, slots) in collected.materials.iter().enumerate() {
        context.check()?;
        let Some(drawn) = meshes.first(index).and_then(|i| items.get(i)?.drawn) else {
            continue;
        };
        let Some(ids) = collected.described.get(index) else {
            continue;
        };
        let palette = collected
            .palette_of
            .get(index)
            .copied()
            .flatten()
            .map(build::palette_id);
        let paints: BTreeMap<_, _> = slots
            .iter()
            .zip(ids)
            .filter_map(|(slot, id)| {
                let desc = descriptions.get((*id)?)?;
                Some((
                    slot.library_index?,
                    materials.paint(desc, palette.as_deref())?,
                ))
            })
            .collect();
        if paints.is_empty() || requests.left == 0 {
            continue;
        }
        p4kx_gltf::plan_viewport_uvs(
            drawn.model,
            drawn.materials,
            fallback.and_then(ArchiveDefaultMaterial::material),
            &options,
            |slot, faces| {
                if let Some(paint) = paints.get(&slot) {
                    requests.coat(&paint.base, faces);
                    if let Some(wear) = &paint.wear {
                        requests.coat(wear, faces);
                    }
                }
            },
        );
    }
    Ok(requests)
}
