// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Character surface hints for the Blender package.

use gltf_json::Root;
use serde_json::value;

use crate::instance::{Instance, MaterialIds};
use crate::materials::Slot;

const FAMILIES: [&str; 3] = ["HumanSkin_V2", "Eye", "HairPBR"];

/// A shared glTF material can represent several source shaders. Only unanimous uses qualify.
pub(crate) fn mark(
    root: &mut Root,
    instances: &[Instance<'_>],
    materials: &[MaterialIds],
    sources: bool,
) -> serde_json::Result<()> {
    let mut families = vec![None; root.materials.len()];
    let mut keys = vec![None; root.materials.len()];
    for (part, (instance, ids)) in instances.iter().zip(materials).enumerate() {
        for (usage, index) in ids {
            let Some(slot) = instance.plan.slot(usage.id) else {
                continue;
            };
            let source = instance.plan.material(slot);
            if sources && let Some(entry) = keys.get_mut(index.value()) {
                let key = match slot {
                    Slot::Library(position) => Some((part, position)),
                    Slot::Default => None,
                };
                let current = entry.get_or_insert(key);
                if *current != key {
                    *current = None;
                }
            }
            let family = FAMILIES
                .into_iter()
                .find(|name| source.shader.eq_ignore_ascii_case(name));
            if let Some(entry) = families.get_mut(index.value()) {
                let current = entry.get_or_insert(family);
                if *current != family {
                    *current = None;
                }
            }
        }
    }
    for ((material, family), key) in root.materials.iter_mut().zip(families).zip(keys) {
        let mut extras = serde_json::Map::new();
        if let Some(shader) = family.flatten() {
            extras.insert("p4kx_shader".into(), shader.into());
        }
        if let Some((part, position)) = key.flatten() {
            extras.insert("p4kx_surface".into(), format!("{part}/{position}").into());
        }
        if !extras.is_empty() {
            material.extras = Some(value::to_raw_value(&extras)?);
        }
    }
    Ok(())
}
