// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap};

use gltf_json as json;
use json::{Index, Root};
use p4kx_model::{Animation, Lod, Model, Transform};
use serde_json::Value;

use crate::MissingSlotPreview;
use crate::factory_bow_reflectance;
use crate::layout::{Layout, MaterialUse, PrimitiveColour};
use crate::material_index::MaterialIndex;
use crate::material_textures::MaterialTextures;
use crate::materials::{MaterialPlan, Slot, build_material, display_name};
use crate::scene_light::SceneLight;
use crate::scene_rig::SceneRig;
use crate::texture_plan::{SlotImages, TextureSet};
use crate::viewport_tiles::ViewportTiles;

/// A glTF node of the scene that holds no model of its own.
pub(crate) struct Wrapper<'m> {
    pub(crate) name: &'m str,
    pub(crate) parent: Option<usize>,
    pub(crate) transform: &'m Transform,
    pub(crate) light: Option<&'m SceneLight>,
}

/// One model written into the document: its nodes hang below the `wrapper` node, or are roots of
/// the scene without one.
pub(crate) struct Instance<'m> {
    pub(crate) model: &'m Model,
    pub(crate) lod: Option<&'m Lod>,
    pub(crate) wrapper: Option<usize>,
    pub(crate) plan: MaterialPlan<'m>,
    /// The earlier instance of the same model, level, material library and palette whose meshes this one
    /// reuses; such an instance plans no blocks and no materials of its own.
    pub(crate) twin: Option<usize>,
}

/// What a document is written from: the `wrappers`, the model `instances` below them, and the
/// skeleton the skinned instances are bound to, if there is one.
pub(crate) struct Content<'a, 'm> {
    pub(crate) wrappers: &'a [Wrapper<'m>],
    pub(crate) instances: &'a [Instance<'m>],
    pub(crate) rig: Option<&'a SceneRig<'m>>,
    pub(crate) animations: &'a [&'m Animation],
    pub(crate) asset_extras: Option<&'a Value>,
    pub(crate) viewport_tiles: Option<&'a ViewportTiles>,
}

pub(crate) type MaterialIds = BTreeMap<MaterialUse, Index<json::Material>>;

#[derive(PartialEq, Eq, Hash)]
struct SharedMaterial {
    definition: String,
    physical_fallback: bool,
    static_overlay: bool,
    inferred_colour: bool,
}

fn images_for_use(
    plan: &MaterialPlan<'_>,
    textures: &TextureSet,
    part: usize,
    slot: Slot,
    usage: MaterialUse,
) -> SlotImages {
    match usage.flat_colour {
        PrimitiveColour::Material if usage.has_uvs => plan.images(textures, part, slot),
        PrimitiveColour::Material => SlotImages::default(),
        PrimitiveColour::Sampled(bits) => SlotImages {
            sampled_colour: Some(bits.map(f32::from_bits)),
            ..SlotImages::default()
        },
        PrimitiveColour::Intact { colour, roughness } => {
            let mut images = if usage.has_uvs {
                textures
                    .unworn
                    .get(&(part, slot))
                    .copied()
                    .unwrap_or_default()
            } else {
                SlotImages::default()
            };
            images.intact_base = Some(colour.map(f32::from_bits));
            images.primary_roughness = Some(f32::from_bits(roughness));
            images
        }
    }
}

const fn material_key(
    slot: Slot,
    flat_colour: PrimitiveColour,
    images: &SlotImages,
) -> (Slot, bool, PrimitiveColour) {
    let has_images = images.sampled_colour.is_some()
        || images.base.is_some()
        || (matches!(flat_colour, PrimitiveColour::Material) && images.intact_base.is_some())
        || images.normal.is_some()
        || images.metallic_roughness.is_some()
        || images.emissive.is_some()
        || images.specular_colour.is_some();
    (slot, has_images, flat_colour)
}

/// Pushes each instance's materials and records their indices and static visibility.
pub(crate) fn materials(
    root: &mut Root,
    layout: &Layout<'_>,
    instances: &[Instance<'_>],
    textures: &TextureSet,
    image_textures: &[Index<json::Texture>],
) -> (Vec<MaterialIds>, MaterialIndex) {
    let mut shared = HashMap::new();
    let mut material_index = MaterialIndex::default();
    let mut requests = 0_usize;
    let ids = instances
        .iter()
        .enumerate()
        .map(|(part, instance)| {
            let mut pushed = BTreeMap::new();
            let mut by_id = MaterialIds::new();
            if instance.twin.is_some() {
                return by_id;
            }
            for usage in layout.part_materials(part) {
                let Some(slot) = instance.plan.slot(usage.id) else {
                    continue;
                };
                let images = images_for_use(&instance.plan, textures, part, slot, usage);
                let key = material_key(slot, usage.flat_colour, &images);
                let index = if let Some(&index) = pushed.get(&key) {
                    index
                } else {
                    requests += 1;
                    let overlay = instance.plan.is_static_overlay(slot);
                    let mut built = built_material(instance, slot, images, image_textures, overlay);
                    let inferred = apply_preview(&mut built, instance.plan.preview(slot));
                    let index = if instances.len() > 1 {
                        let physical =
                            slot == Slot::Default && instance.plan.has_physical_fallback();
                        push_shared(root, &mut shared, built, physical, overlay, inferred)
                    } else {
                        root.push(built)
                    };
                    if inferred {
                        material_index.inferred_colours.insert(index.value());
                    }
                    if overlay {
                        material_index.static_overlays.insert(index.value());
                    }
                    pushed.insert(key, index);
                    index
                };
                by_id.insert(usage, index);
            }
            by_id
        })
        .collect();
    declare_material_extensions(root);
    material_index.shared = requests.saturating_sub(root.materials.len());
    (ids, material_index)
}

fn declare_material_extensions(root: &mut Root) {
    let mut emission = false;
    let mut specular = false;
    let mut transmission = false;
    for extensions in root
        .materials
        .iter()
        .filter_map(|material| material.extensions.as_ref())
    {
        emission |= extensions.emissive_strength.is_some();
        specular |= extensions.specular.is_some();
        transmission |= extensions.transmission.is_some();
    }
    let transformed = root.materials.iter().any(|material| {
        material
            .emissive_texture
            .as_ref()
            .and_then(|texture| texture.extensions.as_ref())
            .is_some_and(|extensions| extensions.texture_transform.is_some())
    });
    for (used, name) in [
        (transformed, "KHR_texture_transform"),
        (emission, "KHR_materials_emissive_strength"),
        (specular, factory_bow_reflectance::EXTENSION),
        (transmission, "KHR_materials_transmission"),
    ] {
        if used {
            root.extensions_used.push(name.to_owned());
        }
    }
}

fn built_material(
    instance: &Instance<'_>,
    slot: Slot,
    images: SlotImages,
    image_textures: &[Index<json::Texture>],
    overlay: bool,
) -> json::Material {
    let material = instance.plan.material(slot);
    let drawn_with = MaterialTextures::resolve(material, images, image_textures);
    build_material(
        material,
        &display_name(material, slot),
        &drawn_with,
        overlay,
    )
}

fn apply_preview(material: &mut json::Material, preview: Option<MissingSlotPreview>) -> bool {
    let Some(MissingSlotPreview::Colour(colour)) = preview else {
        return false;
    };
    let pbr = &mut material.pbr_metallic_roughness;
    if pbr.base_color_texture.is_none() {
        pbr.base_color_factor.0[..3].copy_from_slice(&colour);
    }
    true
}

fn push_shared(
    root: &mut Root,
    shared: &mut HashMap<SharedMaterial, Index<json::Material>>,
    material: json::Material,
    physical_fallback: bool,
    overlay: bool,
    inferred_colour: bool,
) -> Index<json::Material> {
    match serde_json::to_string(&material) {
        Ok(definition) => *shared
            .entry(SharedMaterial {
                definition,
                physical_fallback,
                static_overlay: overlay,
                inferred_colour,
            })
            .or_insert_with(|| root.push(material.clone())),
        Err(_) => root.push(material),
    }
}
