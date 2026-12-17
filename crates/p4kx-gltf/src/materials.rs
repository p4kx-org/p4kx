// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use gltf_json as json;
use json::Index;
use json::material::{AlphaCutoff, PbrBaseColorFactor, PbrMetallicRoughness, StrengthFactor};
use json::validation::Checked::Valid;
use p4kx_model::{Lod, Material, MaterialLibrary, TintPalette};

use crate::factory_bow_reflectance;
use crate::material_alpha::coverage;
use crate::material_textures::MaterialTextures;
use crate::missing_slot_preview::PreviewImages;
use crate::shading::shading;
use crate::texture_plan::{BaseColour, SlotImages, TextureSet};
use crate::texture_roles::sources_with;
use crate::{DisplayRanges, MissingSlotPreview};

mod extensions;
mod projection;

pub(crate) const DECAL_SHADERS: [&str; 2] = ["MeshDecal", "Decal"];

/// Which glTF material a material ID is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Slot {
    /// The sub-material at this position of the library.
    Library(usize),
    /// The engine's default material.
    Default,
}

/// How the material IDs of one level of detail map to materials, and which are not drawn.
pub(crate) struct MaterialPlan<'m> {
    library: Option<&'m MaterialLibrary>,
    slots: BTreeMap<u16, Option<Slot>>,
    default: Cow<'m, Material>,
    overrides: BTreeMap<usize, Material>,
    factory_bow: bool,
    pub(crate) placeholder_box: bool,
    pub(crate) ranges: DisplayRanges<'m>,
    preview: Option<MissingSlotPreview>,
    empty_decal: Option<usize>,
}

impl<'m> MaterialPlan<'m> {
    pub(crate) fn with_fallback(
        library: Option<&'m MaterialLibrary>,
        lod: &'m Lod,
        fallback: Option<&'m Material>,
        images: Option<PreviewImages<'_>>,
    ) -> Self {
        let ids: BTreeSet<u16> = lod.drawable_material_ids().collect();
        let slots: BTreeMap<u16, Option<Slot>> = ids
            .into_iter()
            .map(|id| {
                (
                    id,
                    library.map_or(Some(Slot::Default), |library| {
                        let display = crate::display_material_id(library, lod, id);
                        resolve(library, display, fallback.is_some())
                    }),
                )
            })
            .collect();
        let mut overrides = BTreeMap::new();
        if let Some(library) = library {
            for slot in slots.values().flatten() {
                if let Slot::Library(position) = *slot
                    && let Some(corrected) = library
                        .materials
                        .get(position)
                        .and_then(|material| material.hair_cap_of_body(&library.path))
                {
                    overrides.insert(position, corrected);
                }
            }
        }
        let preview = library
            .filter(|_| slots.values().any(|slot| *slot == Some(Slot::Default)))
            .and_then(|library| MissingSlotPreview::resolve(library, lod, images));
        Self {
            library,
            preview,
            empty_decal: library
                .and_then(|lib| crate::empty_decal_slot(lib, lod))
                .map(usize::from),
            slots,
            default: fallback.map_or_else(|| Cow::Owned(Material::engine_default()), Cow::Borrowed),
            overrides,
            ranges: DisplayRanges::new(library, lod),
            factory_bow: false,
            placeholder_box: false,
        }
    }

    /// Draws the materials that take a palette colour with `palette`, if there is one.
    pub(crate) fn tinted_by(mut self, palette: Option<&TintPalette>) -> Self {
        let (Some(palette), Some(library)) = (palette, self.library) else {
            return self;
        };
        self.factory_bow = factory_bow_reflectance::matches(&library.path, &palette.name);
        for slot in self.slots.values().flatten() {
            if let Slot::Library(position) = *slot {
                let base = self
                    .overrides
                    .get(&position)
                    .or_else(|| library.materials.get(position));
                if let Some(tinted) = base.and_then(|material| palette.apply(material)) {
                    self.overrides.insert(position, tinted);
                }
            }
        }
        self
    }

    /// Returns, for each hair cap whose scalp map was swapped for its body's, the paths of the
    /// swapped map and of the map the file names itself, which the swapped one falls back to.
    pub(crate) fn own_scalp_maps(&self) -> Vec<(String, String)> {
        let Some(library) = self.library else {
            return Vec::new();
        };
        let path = |material: &Material| {
            sources_with(material, false)
                .diffuse
                .map(|source| source.path)
        };
        self.overrides
            .iter()
            .filter_map(|(position, corrected)| {
                let own = library.materials.get(*position)?;
                let (swapped, own) = (path(corrected)?, path(own)?);
                (swapped != own).then_some((swapped, own))
            })
            .collect()
    }

    /// Returns a plan for a model that has no level of detail to draw.
    pub(crate) fn empty() -> Self {
        Self {
            library: None,
            preview: None,
            empty_decal: None,
            slots: BTreeMap::new(),
            default: Cow::Owned(Material::engine_default()),
            overrides: BTreeMap::new(),
            ranges: DisplayRanges::default(),
            factory_bow: false,
            placeholder_box: false,
        }
    }

    /// Returns the slot of `id`, or `None` when nothing is drawn with it.
    pub(crate) fn slot(&self, id: u16) -> Option<Slot> {
        self.slots.get(&id).copied().flatten()
    }

    pub(crate) fn approximates_factory_bow(&self, slot: Slot) -> bool {
        self.factory_bow && slot == Slot::Library(factory_bow_reflectance::SLOT)
    }

    pub(crate) fn preview_panels(&self) -> Option<impl Iterator<Item = u16>> {
        let preview = self.preview?;
        let library = self.library?;
        preview.shared_base_layer(library)?;
        Some(preview.panel_finishes(library)?.into_iter())
    }

    pub(crate) fn images(&self, textures: &TextureSet, part: usize, slot: Slot) -> SlotImages {
        if let (Some(preview), Some(library)) = (self.preview(slot), self.library) {
            return preview
                .images(library, |id| {
                    textures.of(part, Slot::Library(usize::from(id)))
                })
                .unwrap_or_default();
        }
        textures.of(part, slot)
    }

    pub(crate) const fn preview(&self, slot: Slot) -> Option<MissingSlotPreview> {
        match slot {
            Slot::Default => self.preview,
            Slot::Library(_) => None,
        }
    }

    pub(crate) fn is_static_overlay(&self, slot: Slot) -> bool {
        if self.placeholder_box || self.preview(slot) == Some(MissingSlotPreview::Projection) {
            return true;
        }
        let (Some(library), Slot::Library(position)) = (self.library, slot) else {
            return false;
        };
        self.empty_decal == Some(position)
            || library
                .materials
                .get(position)
                .is_some_and(|material| material.is_static_overlay(&library.path))
    }

    /// Returns distinct drawable slots in first material ID order, with all assigned IDs.
    pub(crate) fn drawn_slots(&self) -> Vec<(Slot, Vec<u16>)> {
        let mut by_slot: BTreeMap<Slot, Vec<u16>> = BTreeMap::new();
        let mut order = Vec::new();
        for (&id, &slot) in &self.slots {
            if let Some(slot) = slot {
                by_slot
                    .entry(slot)
                    .or_insert_with(|| {
                        order.push(slot);
                        Vec::new()
                    })
                    .push(id);
            }
        }
        if let Some((source, target)) = self.ranges.shared_material()
            && let Some(slot) = self.slot(target)
            && let Some(ids) = by_slot.get_mut(&slot)
            && let Err(position) = ids.binary_search(&source)
        {
            ids.insert(position, source);
        }
        order
            .into_iter()
            .filter_map(|slot| Some((slot, by_slot.remove(&slot)?)))
            .collect()
    }

    pub(crate) const fn has_physical_fallback(&self) -> bool {
        matches!(self.default, Cow::Borrowed(_))
    }

    /// Returns the number of material IDs drawn with a fallback.
    pub(crate) fn defaulted(&self) -> usize {
        self.slots
            .values()
            .filter(|slot| **slot == Some(Slot::Default))
            .count()
    }

    /// Returns the material of `slot`.
    pub(crate) fn material(&self, slot: Slot) -> &Material {
        match slot {
            Slot::Library(position) => self
                .overrides
                .get(&position)
                .or_else(|| {
                    self.library
                        .and_then(|library| library.materials.get(position))
                })
                .unwrap_or(&self.default),
            Slot::Default => &self.default,
        }
    }
}

fn resolve(library: &MaterialLibrary, id: u16, physical_fallback: bool) -> Option<Slot> {
    let position = if library.single { 0 } else { usize::from(id) };
    if physical_fallback && library.is_empty_slot(id) {
        return Some(Slot::Default);
    }
    match library.materials.get(position) {
        Some(material) if material.hidden() => None,
        Some(_) => Some(Slot::Library(position)),
        None => Some(Slot::Default),
    }
}

/// Returns the name of the material of `slot`: the file's, or `material_<position>`, or `default`.
pub(crate) fn display_name(material: &Material, slot: Slot) -> String {
    if !material.name.is_empty() {
        return material.name.clone();
    }
    match slot {
        Slot::Library(position) => format!("material_{position}"),
        Slot::Default => "default".to_owned(),
    }
}

/// Returns the glTF material that draws `material` with `textures` over its plain colours.
///
/// A hair cap is blended by its density map, which is the alpha of its base colour image; without
/// that image, or in the colours mode, which has none, it is fully transparent, never an opaque
/// shell over the skin. A stencil decal with a stencil map is cut out by that map the same way.
///
/// The diffuse colour multiplies a base colour texture that does not hold the colours already (one
/// made with a specular map does). A normal texture needs no factor. The factors of the
/// metallic-roughness texture are 1 for the channels it carries; for the others the plain value
/// stays. A metal whose base colour image lacks the colours, because it has no specular map, the
/// map failed to load or it has no diffuse map, keeps the plain metal of the colours mode: its
/// specular colour is the base colour factor, which a diffuse texture multiplies, and its
/// metalness is 1. The base colour image of a layered material has the colours of its metal
/// layers in it and the metalness stays 1.
pub(crate) fn build_material(
    material: &Material,
    fallback_name: &str,
    textures: &MaterialTextures,
    static_overlay: bool,
) -> json::Material {
    let (carries_roughness, carries_metalness) = textures
        .metallic_roughness
        .map_or((false, false), |(_, roughness, metallic)| {
            (roughness, metallic)
        });
    let base = textures.base_source();
    let shade = material_shading(material, base);
    let plain_metal = base == Some(BaseColour::Reflection)
        || (shade.metal && base != Some(BaseColour::Baked) && textures.intact_base.is_none());
    let colour = textures.base_colour(material, &shade);
    let (mode, alpha, cutoff) = coverage(material, textures, static_overlay);
    let decal = is_one_of(&material.shader, &DECAL_SHADERS);
    let (emissive_factor, extensions) = extensions::build(material, textures);
    json::Material {
        name: Some(if material.name.is_empty() {
            fallback_name.to_owned()
        } else {
            material.name.clone()
        }),
        alpha_mode: Valid(mode),
        alpha_cutoff: cutoff.map(AlphaCutoff),
        double_sided: decal || material.flags.two_sided(),
        pbr_metallic_roughness: PbrMetallicRoughness {
            base_color_factor: PbrBaseColorFactor([colour[0], colour[1], colour[2], alpha]),
            base_color_texture: textures.base.map(|(index, _)| texture_info(index)),
            metallic_factor: StrengthFactor(if carries_metalness {
                1.0
            } else {
                crate::colour_samples::partial_metal_share(material)
                    .unwrap_or_else(|| f32::from(plain_metal))
            }),
            roughness_factor: StrengthFactor(if carries_roughness {
                1.0
            } else {
                textures.primary_roughness.unwrap_or(shade.roughness)
            }),
            metallic_roughness_texture: textures
                .metallic_roughness
                .map(|(index, _, _)| texture_info(index)),
            ..PbrMetallicRoughness::default()
        },
        normal_texture: textures.normal.map(|index| json::material::NormalTexture {
            index,
            scale: 1.0,
            tex_coord: 0,
            extensions: None,
            extras: json::extras::Extras::default(),
        }),
        emissive_factor,
        emissive_texture: textures
            .emissive
            .map(|index| crate::mapped_emission::texture_info(material, index)),
        extensions,
        ..json::Material::default()
    }
}

pub(crate) fn texture_info(index: Index<json::Texture>) -> json::texture::Info {
    json::texture::Info {
        index,
        tex_coord: 0,
        extensions: None,
        extras: json::extras::Extras::default(),
    }
}

pub(crate) fn is_one_of(shader: &str, names: &[&str]) -> bool {
    names.iter().any(|name| shader.eq_ignore_ascii_case(name))
}

fn material_shading(material: &Material, base: Option<BaseColour>) -> crate::Shading {
    // A solid coat can carry its hue in the reflection even when only the parent maps occlusion.
    if material.shader.eq_ignore_ascii_case("HardSurface")
        && (base == Some(BaseColour::Layered)
            || crate::layer_plan::primary::macro_map(material).is_some()
            || (base.is_none() && crate::layer_plan::primary::flat_reflection(material)))
    {
        crate::shading::preview::painted_shading(material)
    } else if base == Some(BaseColour::Material)
        && let Some(paint) = crate::shading::preview::reflected_paint(material)
    {
        paint
    } else {
        shading(material)
    }
}

/// Returns the GLB base colour factor for `material` in colours mode.
#[must_use]
pub fn base_colour_factor(material: &Material) -> [f32; 3] {
    material_shading(material, None).flat_colour(material)
}

#[cfg(test)]
mod tests;
