// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::Scene;
use crate::TextureLoader;
use crate::glb::GlbOptions;
use crate::instance::Instance;
use crate::materials::MaterialPlan;

type SharingKey = (usize, usize, usize, usize, usize, bool);

/// Collects model instances, linking twins with identical render inputs, and counts LOD substitutions.
pub(super) fn instances_of<'m>(
    scene: &Scene<'m>,
    options: &GlbOptions,
    textures: &dyn TextureLoader,
) -> (Vec<Instance<'m>>, usize) {
    let mut fallbacks = 0;
    let mut first_of: HashMap<SharingKey, usize> = HashMap::new();
    let mut instances: Vec<Instance<'m>> = Vec::new();
    for (position, node) in scene.nodes().iter().enumerate() {
        let Some(part) = node.part else {
            continue;
        };
        let lod = part.model.nearest_lod(options.lod);
        if lod.is_some_and(|lod| lod.level != options.lod) {
            fallbacks += 1;
        }
        let twin = lod.and_then(|lod| {
            let key = (
                std::ptr::from_ref(part.model).addr(),
                std::ptr::from_ref(lod).addr(),
                std::ptr::from_ref(part.materials).addr(),
                part.palette
                    .map_or(0, |palette| std::ptr::from_ref(palette).addr()),
                part.fallback
                    .map_or(0, |material| std::ptr::from_ref(material).addr()),
                part.placeholder_box,
            );
            match first_of.entry(key) {
                Entry::Occupied(first) => Some(*first.get()),
                Entry::Vacant(slot) => {
                    slot.insert(instances.len());
                    None
                }
            }
        });
        let plan = lod.map_or_else(MaterialPlan::empty, |lod| {
            let mut plan = MaterialPlan::with_fallback(
                part.materials.library(),
                lod,
                part.fallback,
                twin.is_none()
                    .then(|| options.preview_images(textures))
                    .flatten(),
            );
            plan.placeholder_box = part.placeholder_box;
            if twin.is_some() {
                plan
            } else {
                plan.tinted_by(part.palette)
            }
        });
        instances.push(Instance {
            model: part.model,
            lod,
            wrapper: Some(position),
            plan,
            twin,
        });
    }
    (instances, fallbacks)
}
