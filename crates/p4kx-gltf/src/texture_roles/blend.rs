// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolves common reflectance for two painted finishes.

use p4kx_model::{DIFFUSE_SLOT, Material, is_diffuse_map};

use super::{SPECULAR_SLOT, Sources, canonical, illum_reflectance, unique_file};

/// Returns the secondary diffuse file when both finishes unambiguously share reflectance.
pub(crate) fn shared_reflection_diffuse<'m>(
    material: &'m Material,
    maps: &Sources,
) -> Option<&'m str> {
    let specular = &maps.specular.as_ref()?.file;
    if unique_file(material, DIFFUSE_SLOT)? != maps.diffuse.as_ref()?.file
        || unique_file(material, SPECULAR_SLOT)? != specular
        || !unique_file(material, "TexSlot10")?.eq_ignore_ascii_case(specular)
        || material
            .textures
            .iter()
            .filter(|slot| slot.map == "TexSlot12")
            .nth(1)
            .is_some()
    {
        return None;
    }
    unique_file(material, "TexSlot9")
}

/// A masked metal blend can share its reflectance map across distinct diffuse maps.
pub(crate) fn shares_blend_specular(material: &Material, metal: bool, maps: &Sources) -> bool {
    if !illum_reflectance(material)
        || !material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "BLENDLAYER")
    {
        return false;
    }
    let (Some(diffuse), Some(secondary)) =
        (&maps.diffuse, shared_reflection_diffuse(material, maps))
    else {
        return false;
    };
    secondary.eq_ignore_ascii_case(&diffuse.file)
        || (metal
            && is_diffuse_map(DIFFUSE_SLOT, secondary)
            && canonical(secondary).is_some()
            && unique_file(material, "TexSlot12")
                .and_then(canonical)
                .is_some())
}
