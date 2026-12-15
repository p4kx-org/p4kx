// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

pub(super) use p4kx_extraction::ATLAS_MIP;
use p4kx_extraction::LoadedTexture;

use super::AssemblyScene;

/// Flat colours of the regions of one atlas referenced by the shared draw groups.
pub(super) struct AtlasSamples {
    texture: LoadedTexture,
    colours: HashMap<u32, Option<[f32; 3]>>,
}

impl AtlasSamples {
    pub(super) fn new(texture: LoadedTexture) -> Self {
        Self {
            texture,
            colours: HashMap::new(),
        }
    }

    pub(super) fn colour(&mut self, scene: &AssemblyScene, group: u32) -> Option<[f32; 3]> {
        let range = scene.groups.get(group as usize)?;
        *self.colours.entry(group).or_insert_with(|| {
            let first = range.first_index as usize;
            let end = first.checked_add(range.index_count as usize)?;
            let indices = scene.indices.get(first..end)?;
            p4kx_extraction::atlas_colour(&self.texture, indices, |index| {
                let &[px, py, pz, _, _, _, u, v] = scene.vertices.get(index as usize)?;
                Some(([px, py, pz], [u, v]))
            })
        })
    }
}
