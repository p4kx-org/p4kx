// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects a single image and its linear colour multiplier.

use p4kx_model::{DIFFUSE_SLOT, Material};

use super::is_colour_atlas;
use crate::layer_plan::primary;
use crate::shading::{self, preview};
use crate::texture_roles::{self, Sources, unique_file};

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
    unique_file(material, name).is_some_and(|file| {
        p4kx_model::texture_suffix(file).eq_ignore_ascii_case("diff")
            && texture_roles::canonical(file).is_some()
    })
}

fn chromatic_image(material: &Material, maps: &Sources, selected: &str) -> bool {
    let has = |name| material.string_gen_mask.split('%').any(|flag| flag == name);
    if !preview::chromatic(material.specular)
        || preview::chromatic(material.diffuse)
        || crate::material_alpha::uses_alpha(material)
        || has("STENCIL_MAP")
        || !diffuse_image(material, DIFFUSE_SLOT)
    {
        return false;
    }
    let Some(diffuse) = &maps.diffuse else {
        return false;
    };
    if is_colour_atlas(&diffuse.path) {
        return false;
    }
    let blend = has("BLENDLAYER");
    let Some(specular) = &maps.specular else {
        return !blend
            && has("NORMAL_MAP")
            && !texture_roles::illum_reflectance(material)
            && !shading::is_metal(material)
            && material.textures.len() == 2
            && maps.normal.is_some()
            && unique_file(material, "TexSlot2").is_some()
            && selected == diffuse.path;
    };
    // A shared reflection can be the only colour image common to both finishes.
    blend
        && texture_roles::illum_reflectance(material)
        && !is_colour_atlas(&specular.path)
        && texture_roles::shared_reflection_diffuse(material, maps).is_some_and(|file| {
            p4kx_model::texture_suffix(file).eq_ignore_ascii_case("diff")
                && !is_colour_atlas(file)
                && (selected == specular.path
                    || (selected == diffuse.path && file.eq_ignore_ascii_case(&diffuse.file)))
        })
}

/// Selects a single unambiguous colour source for an opaque metal blend.
pub(crate) fn shared_metal(material: &Material, maps: &Sources) -> bool {
    maps.refused.is_empty()
        && preview::shared_metal(material, maps)
        && material.stencil_motif().is_none()
        && maps
            .specular
            .as_ref()
            .is_some_and(|map| chromatic_image(material, maps, &map.path))
}

/// Both opaque metal finishes modulate the same tile with a neutral reflection.
pub(crate) fn shared_metal_tile(material: &Material, maps: &Sources) -> bool {
    shading::is_dark_metal(material)
        && crate::texture_pixels::metal_share(material.specular) >= 1.0
        && shared_blend_tile(material, maps)
}

/// A black primary diffuse multiplier leaves only the constant reflection contribution.
pub(crate) fn partial_metal_share(material: &Material) -> Option<f32> {
    if !material.layers.is_empty()
        || !preview::black(material.diffuse)
        || !shading::is_named_metal(material)
        || !texture_roles::plain_illum(material)
        || material.glow > 0.0
        || !preview::black(material.emissive)
    {
        return None;
    }
    let share = crate::texture_pixels::metal_share(material.specular);
    if !(share > 0.0 && share < 1.0) {
        return None;
    }
    let maps = texture_roles::sources(material);
    shared_blend_tile(material, &maps).then_some(share)
}

fn shared_blend_tile(material: &Material, maps: &Sources) -> bool {
    let Some(diffuse) = &maps.diffuse else {
        return false;
    };
    let has = |name| material.string_gen_mask.split('%').any(|flag| flag == name);
    has("BLENDLAYER")
        && has("NORMAL_MAP")
        && !has("STENCIL_MAP")
        && !texture_roles::illum_reflectance(material)
        && material.stencil().is_none()
        && !crate::material_alpha::uses_alpha(material)
        && !preview::chromatic(material.specular)
        && maps.specular.is_none()
        && maps.normal.is_some()
        && !is_colour_atlas(&diffuse.path)
        && diffuse_image(material, DIFFUSE_SLOT)
        && unique_file(material, "TexSlot9")
            .is_some_and(|file| file.eq_ignore_ascii_case(&diffuse.file))
        && unique_file(material, "TexSlot2").is_some_and(|file| {
            unique_file(material, "TexSlot3").is_some_and(|other| other.eq_ignore_ascii_case(file))
        })
        && unique_file(material, "TexSlot12").is_some_and(|file| {
            p4kx_model::texture_suffix(file).eq_ignore_ascii_case("blnd")
                && texture_roles::canonical(file).is_some()
        })
        && material.textures.len() == 5
}

fn tinted_diffuse(material: &Material, maps: &Sources) -> bool {
    let Some(base) = unique_file(material, DIFFUSE_SLOT) else {
        return false;
    };
    if is_colour_atlas(base)
        || material.stencil().is_some()
        || preview::chromatic(material.specular)
        || crate::texture_pixels::metal_share(material.specular) > 0.0
    {
        return false;
    }
    let blend = material
        .string_gen_mask
        .split('%')
        .any(|flag| flag == "BLENDLAYER");
    if !crate::material_alpha::uses_alpha(material) {
        return blend && diffuse_image(material, "TexSlot9");
    }
    // A masked blend has one coverage image only when both finishes share it.
    material.alpha_test > 0.0
        && maps.specular.is_some()
        && maps.normal.is_some()
        && diffuse_image(material, DIFFUSE_SLOT)
        && unique_file(material, "TexSlot2").is_some()
        && unique_file(material, "TexSlot4").is_some()
        && (!blend
            || unique_file(material, "TexSlot9")
                .is_some_and(|file| file.eq_ignore_ascii_case(base)))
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
    if let Some(selected) = path.as_deref()
        && chromatic_image(material, &maps, selected)
    {
        return path.map(|image| (image, factor));
    }
    let Some(diffuse) = &maps.diffuse else {
        // A bare metal's reflectance carries no cutout coverage.
        let specular = maps.specular?;
        return (material.alpha_test == 0.0
            && preview::white(factor)
            && texture_roles::reflects_without_diffuse(material)
            && shading::is_dark_metal(material)
            && !is_colour_atlas(&specular.path)
            && path.as_ref() == Some(&specular.path))
        .then_some((specular.path, factor));
    };
    if path.as_ref() == Some(&diffuse.path) && shared_metal_tile(material, &maps) {
        return path.map(|image| (image, factor));
    }
    let tinted = !preview::white(factor) && tinted_diffuse(material, &maps);
    if !(p4kx_model::texture_suffix(&diffuse.file).eq_ignore_ascii_case("diff")
        || unmasked_diffuse(&diffuse.file))
        || path.as_ref() != Some(&diffuse.path)
        || (!preview::white(factor) && !tinted)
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
            && !(tinted
                && diffuse_image(material, "TexSlot4")
                && diffuse_image(material, "TexSlot12")))
    {
        return None;
    }
    path.map(|image| (image, factor))
}
