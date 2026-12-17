// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Diffuse coverage of Illum decals with optional companion maps.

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

    /// Recognizes a matte stain whose only map supplies both colour and coverage.
    pub(crate) fn is_masked_stain(&self) -> bool {
        const FLAGS: [&str; 3] = ["USE_DAMAGE_MAP", "VERTCOLORS", "DECAL"];
        self.alpha_test > 0.0
            && self.alpha_test < self.opacity
            && self.opacity < 1.0
            && self.textures.len() == 1
            && self.layers.is_empty()
            && self.palette.is_none()
            && !self.tinted
            && self.glow == 0.0
            && self
                .specular
                .iter()
                .chain(&self.emissive)
                .all(|&value| value == 0.0)
            && exact_flags(&self.string_gen_mask, FLAGS)
            && self.has_matching_decal_maps()
            && self.decal_scale().is_some()
    }

    /// A black marking with a paired normal uses diffuse alpha for its silhouette.
    pub(crate) fn paired_marking_opacity(&self) -> Option<f32> {
        const FLAGS: [&str; 4] = ["NORMAL_MAP", "USE_DAMAGE_MAP", "VERTCOLORS", "DECAL"];
        if self.alpha_test > 1.0
            || self.diffuse.iter().chain(&self.emissive).any(|&v| v != 0.0)
            || self.glow != 0.0
            || !self.layers.is_empty()
            || !exact_flags(&self.string_gen_mask, FLAGS)
            || !self.has_paired_decal_maps()
        {
            return None;
        }
        self.decal_scale()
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
        self.textures.len() == 1
            || stem("TexSlot2", "ddna").is_some_and(|normal| normal.eq_ignore_ascii_case(atlas))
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
    exact_flags(mask, FLAGS)
}

fn exact_flags<const N: usize>(mask: &str, required: [&str; N]) -> bool {
    let flags = mask.split('%').filter(|flag| !flag.is_empty());
    flags.clone().count() == N
        && required
            .into_iter()
            .all(|required| flags.clone().any(|flag| flag == required))
}
