// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use gltf_json::Root;
use serde_json::{Map, value::to_raw_value};

/// Keeps material identity and static visibility separate from the authored shader flags.
#[derive(Default)]
pub(crate) struct MaterialIndex {
    pub(crate) shared: usize,
    pub(crate) swatches: BTreeMap<usize, [f32; 3]>,
    pub(crate) static_overlays: BTreeSet<usize>,
    pub(crate) inferred_colours: BTreeSet<usize>,
    pub(crate) panel_sources: Option<(usize, Vec<usize>)>,
}

impl MaterialIndex {
    pub(crate) fn authored(&self, index: usize) -> bool {
        !self.inferred_colours.contains(&index) && !self.static_overlays.contains(&index)
    }

    pub(crate) fn write(&self, root: &mut Root) -> serde_json::Result<()> {
        for (index, material) in root.materials.iter_mut().enumerate() {
            let mut extras = Map::new();
            extras.insert("p4kx_index".to_owned(), index.into());
            if self.static_overlays.contains(&index) {
                extras.insert("p4kx_static_overlay".to_owned(), true.into());
            }
            if self.inferred_colours.contains(&index) {
                extras.insert("p4kx_inferred_colour".to_owned(), true.into());
                if let Some((target, sources)) = &self.panel_sources
                    && *target == index
                {
                    extras.insert("p4kx_panel_sources".to_owned(), serde_json::json!(sources));
                }
            }
            if let Some(colour) = self.swatches.get(&index) {
                let pbr = &material.pbr_metallic_roughness;
                extras.insert(
                    "p4kx_solid".to_owned(),
                    serde_json::json!({
                        "colour": colour,
                        "factor": &pbr.base_color_factor.0[..3],
                        "metallic": pbr.metallic_factor.0,
                    }),
                );
            }
            material.extras = Some(to_raw_value(&extras)?);
        }
        Ok(())
    }
}
