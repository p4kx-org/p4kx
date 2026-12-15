// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{LayerSurface, Material, MaterialLayer, TextureRole as Role, TextureSlot};

use super::{LayerMaps, LayerPlan, LayerTarget, Layered};
use crate::shading::preview;
use crate::texture_report::TextureRole;
use crate::texture_roles::{Source, canonical};

const MAX_TILING: f32 = 4096.0;
const TEXTURE_MODIFIER: &str = "TexMod";
const SPECULAR_MAPS_FLAG: &str = "USE_SPECULAR_MAPS";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerMap {
    Diffuse,
    Normal,
    Specular,
}

impl LayerMap {
    pub(crate) const fn role(self) -> TextureRole {
        match self {
            Self::Diffuse => TextureRole::Diffuse,
            Self::Normal => TextureRole::Normal,
            Self::Specular => TextureRole::Specular,
        }
    }

    pub(crate) const fn source(self, layer: &LayerPlan) -> Option<&(Source, [f32; 2])> {
        match self {
            Self::Diffuse => layer.diffuse.as_ref(),
            Self::Normal => layer.normal.as_ref(),
            Self::Specular => layer.specular_map.as_ref(),
        }
    }
}

impl Layered {
    pub(crate) fn required_paths(&self, maps: LayerMaps) -> impl Iterator<Item = &str> {
        self.size_sources(maps)
            .filter(|(role, _)| *role != TextureRole::Specular)
            .map(|(_, source)| source.path.as_str())
    }
}

pub(super) fn uses_macro_ao(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("HardSurface")
        && material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "MACRO_AO_MAP")
}

/// Selects the sole colour multiplier of a solid palette coat.
pub(crate) fn flat_paint_map(material: &Material) -> Option<String> {
    if !uses_macro_ao(material)
        || material.alpha_test > 0.0
        || material.opacity < 1.0
        || crate::material_alpha::uses_alpha(material)
        || material.stencil().is_some()
        || material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "STENCIL_MAP")
    {
        return None;
    }
    let primary = match material.layers.as_slice() {
        [primary] => primary,
        [primary, wear]
            if material.wear_blend() == 0.0
                && wear.attribute("Name")?.eq_ignore_ascii_case("Wear") =>
        {
            primary
        }
        _ => return None,
    };
    let surface = primary.surface.as_ref()?;
    if !primary.attribute("Name")?.eq_ignore_ascii_case("Primary")
        || !preview::has_paint(primary)
        || preview::black(primary.palette_entry?.tint)
        || !surface.is_layer_shader()
        || surface.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(p4kx_model::DIFFUSE_SLOT)
                || slot.is_layer_reflectance(false)
        })
        || material.textures.iter().any(|slot| {
            !matches!(
                material.texture_role(&slot.map, &slot.file),
                Role::Diffuse | Role::Normal
            )
        })
    {
        return None;
    }
    let path = crate::diffuse_texture_path(material)?;
    (!crate::is_colour_atlas(&path)).then_some(path)
}

/// Returns the UV scale of an opaque macro map, including the default single repeat.
pub(crate) fn macro_scale(material: &Material, diffuse: &Source) -> Option<f32> {
    if diffuse.opacity
        || !uses_macro_ao(material)
        || (crate::material_alpha::uses_alpha(material) && !super::uses_layer_cutout(material))
    {
        return None;
    }
    let scale = material
        .public_params
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("MacroTiling"))
        .and_then(|(_, value)| number(value))
        .unwrap_or(1.0);
    Some(scale)
}

/// A macro map modulates the resolved paint without replacing its colour tiles.
pub(crate) fn export_layers(material: &Material, diffuse: Option<&Source>) -> Option<Layered> {
    let Some(own) = diffuse else {
        return super::layered_of(material);
    };
    let repeats = macro_scale(material, own)?;
    let mut plan = super::layered_of(material).filter(Layered::has_colour_map)?;
    plan.macro_ao = Some((own.clone(), [repeats; 2]));
    Some(plan)
}

fn number(value: &str) -> Option<f32> {
    value
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.min(MAX_TILING))
}

fn modifier<'slot>(textures: impl Iterator<Item = &'slot TextureSlot>, name: &str) -> f32 {
    textures
        .flat_map(|texture| &texture.children)
        .filter(|child| child.name.eq_ignore_ascii_case(TEXTURE_MODIFIER))
        .flat_map(|child| &child.attributes)
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, value)| number(value))
        .unwrap_or(1.0)
}

fn repeats_of<'slot>(
    layer: &MaterialLayer,
    textures: impl Iterator<Item = &'slot TextureSlot> + Clone,
) -> [f32; 2] {
    let all = layer.attribute("UVTiling").and_then(number).unwrap_or(1.0);
    let tiling = [
        modifier(textures.clone(), "TileU"),
        modifier(textures, "TileV"),
    ];
    tiling.map(|value| (value * all).min(MAX_TILING))
}

pub(super) fn repeats(layer: &MaterialLayer, textures: &[TextureSlot], slot: &str) -> [f32; 2] {
    repeats_of(layer, textures.iter().filter(|texture| texture.map == slot))
}

pub(super) fn selected_specular(
    material: &Material,
    layer: &MaterialLayer,
    surface: &LayerSurface,
    target: LayerTarget,
    refused: &mut Vec<(TextureRole, String)>,
) -> Option<(Source, [f32; 2])> {
    let painted = preview::has_paint(layer);
    let enabled = material
        .string_gen_mask
        .split('%')
        .skip(1)
        .any(|flag| flag == SPECULAR_MAPS_FLAG);
    // Bare metal can have only a reflectance map, without a diffuse lobe to blend.
    let bare = (preview::black(surface.diffuse)
        || (preview::white(surface.diffuse) && preview::white(surface.specular)))
        && !surface
            .textures
            .iter()
            .any(|slot| slot.map == p4kx_model::DIFFUSE_SLOT);
    if !material.shader.eq_ignore_ascii_case("HardSurface")
        || !surface.is_layer_shader()
        || painted
        || !(enabled || bare)
    {
        return None;
    }
    // A metal with no diffuse lobe can reuse a colour tile as its explicit reflection map.
    let reflectance_tile = target == LayerTarget::Export
        && enabled
        && bare
        && preview::black(surface.diffuse)
        && preview::white(surface.specular);
    let slot = surface
        .textures
        .iter()
        .find(|slot| slot.is_layer_reflectance(reflectance_tile))?;
    let Some(path) = canonical(&slot.file) else {
        refused.push((TextureRole::Specular, slot.file.clone()));
        return None;
    };
    let source = Source {
        path,
        file: slot.file.clone(),
        gloss: false,
        opacity: false,
    };
    Some((source, repeats_of(layer, std::iter::once(slot))))
}
