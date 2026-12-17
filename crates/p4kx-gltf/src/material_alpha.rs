// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! How a material is blended: its alpha mode, factor and cutoff.

use gltf_json as json;
use json::material::AlphaMode;
use p4kx_model::{Material, TextureRole};

use crate::material_textures::MaterialTextures;
use crate::materials::{DECAL_SHADERS, is_one_of};
use crate::texture_roles::sources_with;

const HAIR_CARD_SHADERS: [&str; 1] = ["HairPBR"];
const HAIR_CARD_CUTOFF: f32 = 0.5;

/// The alpha mode of `material`, its alpha factor and its alpha cutoff.
///
/// The opacity of a stencil decal drawn by its stencil map counts times its `StencilOpacity`.
pub(crate) fn alpha_of(material: &Material) -> (AlphaMode, f32, Option<f32>) {
    if let Some(opacity) = material
        .masked_decal_opacity()
        .or_else(|| material.blended_decal_opacity())
    {
        return (AlphaMode::Blend, opacity, None);
    }
    let stencil = material
        .stencil_motif()
        .map_or(1.0, |stencil| stencil.opacity);
    let opacity = material.opacity.clamp(0.0, 1.0) * stencil;
    let decal = is_one_of(&material.shader, &DECAL_SHADERS);
    let glass = material.is_glass();
    if material.alpha_test > 0.0 {
        (
            AlphaMode::Mask,
            if material.is_transparent_effect() {
                opacity
            } else {
                1.0
            },
            Some(material.alpha_test.clamp(0.0, 1.0)),
        )
    } else if material.is_hair_cap() {
        (AlphaMode::Blend, 1.0, None)
    } else if is_hair_cards(material) {
        (AlphaMode::Mask, 1.0, Some(HAIR_CARD_CUTOFF))
    } else if glass && material.tinted_pane_reflectance().is_some() {
        // Transmission carries the tint. Alpha represents geometric coverage.
        (AlphaMode::Opaque, 1.0, None)
    } else if glass {
        (AlphaMode::Blend, material.glass_opacity(opacity), None)
    } else if decal || opacity < 1.0 {
        (AlphaMode::Blend, opacity, None)
    } else {
        (AlphaMode::Opaque, 1.0, None)
    }
}

/// Returns whether `material` draws hair cards: a `HairPBR` material without a diffuse map whose
/// `TexSlot1` is an opacity map, which cuts the cards out.
pub(crate) fn is_hair_cards(material: &Material) -> bool {
    is_one_of(&material.shader, &HAIR_CARD_SHADERS)
        && !material.is_hair_cap()
        && sources_with(material, true)
            .diffuse
            .is_some_and(|source| source.opacity)
}

/// Returns whether `material` is drawn with transparency, so that the alpha channel of its
/// diffuse texture counts.
pub(crate) fn uses_alpha(material: &Material) -> bool {
    alpha_of(material).0 != AlphaMode::Opaque
}

/// Luminous parallax decals carry their coverage in a separate linear RGB mask.
pub(crate) fn decal_mask(material: &Material) -> Option<&str> {
    if !material.shader.eq_ignore_ascii_case("MeshDecal")
        || material.alpha_test <= 0.0
        || material.glow <= 0.0
        || !material.emissive.iter().any(|channel| *channel > 0.0)
        || material.is_stencil_decal()
        || !material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "PARALLAX_OCCLUSION_MAPPING")
        || !material
            .textures
            .iter()
            .any(|slot| p4kx_model::is_diffuse_map(&slot.map, &slot.file))
    {
        return None;
    }
    let mut masks = material.textures.iter().filter(|slot| {
        slot.map.eq_ignore_ascii_case("TexSlot6")
            && p4kx_model::texture_suffix_lowercase(&slot.file) == "mask"
    });
    let mask = masks.next()?;
    masks.next().is_none().then_some(mask.file.as_str())
}

/// A normal map cannot supply a missing decal's colour or coverage.
fn needs_decal_motif(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("MeshDecal")
        && material.alpha_test == 0.0
        && material.layers.is_empty()
        && material.palette.is_none()
        && !material.tinted
        && !material.is_stencil_decal()
        && crate::shading::preview::white(material.diffuse)
        && crate::texture_pixels::metal_share(material.specular) == 0.0
        && (material.glow <= 0.0 || crate::shading::preview::black(material.emissive))
        && material.has_diffuse_map()
        && material.textures.iter().all(|slot| {
            !slot.file.trim_start().starts_with('$')
                && matches!(
                    material.texture_role(&slot.map, &slot.file),
                    TextureRole::Diffuse | TextureRole::Normal
                )
        })
}

/// Static overlays and decals without their required mask retain their geometry at zero coverage.
pub(crate) fn coverage(
    material: &Material,
    textures: &MaterialTextures,
    static_overlay: bool,
) -> (AlphaMode, f32, Option<f32>) {
    if static_overlay {
        return (AlphaMode::Blend, 0.0, None);
    }
    if decal_mask(material).is_some() {
        let opacity = if textures.base.is_some() {
            material.opacity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        return (AlphaMode::Blend, opacity, None);
    }
    let (mode, alpha, cutoff) = alpha_of(material);
    let masked_decal = mode == AlphaMode::Mask && material.shader.eq_ignore_ascii_case("MeshDecal");
    let missing_image = textures.base.is_none()
        && (masked_decal
            || material.is_hair_cap()
            || material.is_stencil_decal()
            || needs_decal_motif(material));
    let missing_coverage = material.blended_decal_opacity().is_some()
        && (textures.base.is_none() || textures.minimum_alpha.unwrap_or(u8::MAX) == u8::MAX);
    let missing_mask = material.is_masked_illum_decal()
        && (textures.base.is_none()
            || textures.minimum_alpha.is_none_or(|minimum| {
                f32::from(minimum) / f32::from(u8::MAX) >= cutoff.unwrap_or(material.alpha_test)
            }));
    (
        mode,
        if missing_image || missing_mask || missing_coverage {
            0.0
        } else {
            alpha
        },
        cutoff,
    )
}
