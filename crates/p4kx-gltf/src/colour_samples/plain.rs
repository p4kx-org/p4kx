// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects a single image and its linear colour multiplier.

use p4kx_model::Material;

use super::is_colour_atlas;
use crate::layer_plan::primary;
use crate::shading::preview;
use crate::texture_roles;

pub(super) fn unmasked_diffuse(path: &str) -> bool {
    p4kx_model::texture_suffix(path).eq_ignore_ascii_case("diff-no-mask")
}

fn unlayered_macro(material: &Material) -> Option<(String, [f32; 3])> {
    let [slot] = material.textures.as_slice() else {
        return None;
    };
    if crate::material_alpha::uses_alpha(material)
        || material.tinted
        || material.palette.is_some()
        || material.stencil().is_some()
        || !preview::white(material.diffuse)
        || !preview::white(material.specular)
        || !p4kx_model::texture_suffix(&slot.file).eq_ignore_ascii_case("diff")
    {
        return None;
    }
    let source = texture_roles::sources(material).diffuse?;
    let scale = crate::layer_plan::macro_scale(material, &source)?;
    let (factor, path) = preview::preview_base(material, true);
    (scale.to_bits() == 1.0_f32.to_bits()
        && !is_colour_atlas(&source.path)
        && path.as_ref() == Some(&source.path))
    .then_some((source.path, factor))
}

fn diffuse_image(material: &Material, name: &str) -> bool {
    let mut slots = material.textures.iter().filter(|slot| slot.map == name);
    slots.next().is_some_and(|slot| {
        p4kx_model::texture_suffix(&slot.file).eq_ignore_ascii_case("diff")
            && texture_roles::canonical(&slot.file).is_some()
    }) && slots.next().is_none()
}

fn tinted_blend(material: &Material, path: &str) -> bool {
    !is_colour_atlas(path)
        && !crate::material_alpha::uses_alpha(material)
        && material.stencil().is_none()
        && !preview::chromatic(material.specular)
        && crate::texture_pixels::metal_share(material.specular) == 0.0
        && material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "BLENDLAYER")
        && material
            .textures
            .iter()
            .filter(|slot| slot.map == p4kx_model::DIFFUSE_SLOT)
            .count()
            == 1
        && diffuse_image(material, "TexSlot9")
}

pub(super) fn sample(material: &Material) -> Option<(String, [f32; 3])> {
    if !material.layers.is_empty() {
        let (source, scale) = primary::macro_map(material)?;
        return (scale.to_bits() == 1.0_f32.to_bits())
            .then(|| (source.path, preview::preview_base(material, false).0));
    }
    if material.shader.eq_ignore_ascii_case("HardSurface") {
        return unlayered_macro(material);
    }
    if !texture_roles::plain_illum(material) || material.stencil_motif().is_some() {
        return None;
    }
    let maps = texture_roles::sources(material);
    let (factor, path) = preview::preview_base(material, true);
    if !maps.refused.is_empty() {
        return None;
    }
    let Some(diffuse) = maps.diffuse else {
        // A bare metal's reflectance carries no cutout coverage.
        let specular = maps.specular?;
        return (material.alpha_test == 0.0
            && preview::white(factor)
            && texture_roles::reflects_without_diffuse(material)
            && crate::shading::is_dark_metal(material)
            && !is_colour_atlas(&specular.path)
            && path.as_ref() == Some(&specular.path))
        .then_some((specular.path, factor));
    };
    let blended = !preview::white(factor) && tinted_blend(material, &diffuse.path);
    if !(p4kx_model::texture_suffix(&diffuse.file).eq_ignore_ascii_case("diff")
        || unmasked_diffuse(&diffuse.file))
        || path.as_ref() != Some(&diffuse.path)
        || (!preview::white(factor) && !blended)
    {
        return None;
    }
    if let Some(specular) = maps.specular {
        if !texture_roles::illum_reflectance(material)
            || (!preview::white(material.specular)
                && crate::texture_pixels::metal_share(material.specular) >= 1.0)
            || (is_colour_atlas(&specular.path) && !is_colour_atlas(&diffuse.path))
        {
            return None;
        }
    } else if crate::texture_pixels::metal_share(material.specular) > 0.0
        || (texture_roles::illum_reflectance(material)
            && !(blended
                && diffuse_image(material, "TexSlot4")
                && diffuse_image(material, "TexSlot12")))
    {
        return None;
    }
    Some((diffuse.path, factor))
}
