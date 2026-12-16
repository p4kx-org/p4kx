// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Continuous Illum coverage from a diffuse atlas with paired maps.

use crate::Material;
use crate::mtl_texture::DIFFUSE_SLOT;

#[cfg(test)]
mod tests;

impl Material {
    /// Identifies a translucent atlas within Illum materials without an alpha test.
    pub(crate) fn uses_illum_decal_map(&self) -> bool {
        self.opacity > 0.0
            && self.opacity < 1.0
            && self.textures.len() == 3
            && self.layers.is_empty()
            && self.palette.is_none()
            && !self.tinted
            && has_atlas_flags(&self.string_gen_mask)
            && !self.public_params.iter().any(|(name, _)| {
                name.eq_ignore_ascii_case("DecalDiffuseOpacity")
                    || name.eq_ignore_ascii_case("DecalAlphaMult")
            })
            && self.has_matching_decal_maps()
    }

    /// Checks the two-map decal without a tint or a separate specular channel.
    pub(crate) fn has_paired_decal_maps(&self) -> bool {
        self.textures.len() == 2
            && self.palette.is_none()
            && !self.tinted
            && self.has_matching_decal_maps()
    }

    fn has_matching_decal_maps(&self) -> bool {
        let stem = |slot: &str, suffix: &str| {
            let map = self
                .textures
                .iter()
                .find(|map| map.map.eq_ignore_ascii_case(slot))?;
            let path = map.file.trim();
            let (file, extension) = path.rsplit_once('.')?;
            let (base, role) = file.rsplit_once('_')?;
            (!base.is_empty()
                && !base.starts_with('$')
                && !extension.is_empty()
                && role.eq_ignore_ascii_case(suffix))
            .then_some(base)
        };
        let Some(atlas) = stem(DIFFUSE_SLOT, "diff") else {
            return false;
        };
        stem("TexSlot2", "ddna").is_some_and(|normal| normal.eq_ignore_ascii_case(atlas))
            && (self.textures.len() == 2
                || stem("TexSlot4", "spec")
                    .is_some_and(|specular| specular.eq_ignore_ascii_case(atlas)))
    }
}

fn has_atlas_flags(mask: &str) -> bool {
    const FLAGS: [&str; 5] = [
        "NORMAL_MAP",
        "SPECULAR_MAP",
        "USE_DAMAGE_MAP",
        "VERTCOLORS",
        "DECAL_OPACITY_MAP",
    ];
    let flags = mask.split('%').filter(|flag| !flag.is_empty());
    flags.clone().count() == FLAGS.len()
        && FLAGS
            .into_iter()
            .all(|required| flags.clone().any(|flag| flag == required))
}
