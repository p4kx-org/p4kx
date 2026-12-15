// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use gltf_json::Root;
use serde_json::{Map, value::to_raw_value};

/// Keeps material identity and static visibility separate from the authored shader flags.
#[derive(Default)]
pub(crate) struct MaterialIndex {
    pub(crate) shared: usize,
    pub(crate) static_overlays: BTreeSet<usize>,
    pub(crate) inferred_colours: BTreeSet<usize>,
}

impl MaterialIndex {
    pub(crate) fn write(&self, root: &mut Root) -> serde_json::Result<()> {
        for (index, material) in root.materials.iter_mut().enumerate() {
            let mut extras = Map::new();
            extras.insert("p4kx_index".to_owned(), index.into());
            if self.static_overlays.contains(&index) {
                extras.insert("p4kx_static_overlay".to_owned(), true.into());
            }
            if self.inferred_colours.contains(&index) {
                extras.insert("p4kx_inferred_colour".to_owned(), true.into());
            }
            material.extras = Some(to_raw_value(&extras)?);
        }
        Ok(())
    }
}
