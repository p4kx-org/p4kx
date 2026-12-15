// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::mtl_texture::{DIFFUSE_SLOT, texture_suffix};
use crate::{CompanionResolver, Material, MaterialLibrary, TextureSlot};

/// The least value of every channel of a white diffuse colour.
const WHITE_FROM: f32 = 0.99;

fn pom_atlas<'a>(texture: &'a TextureSlot, slot: &str, suffix: &str) -> Option<&'a str> {
    let path = texture.file.trim();
    if !texture.map.eq_ignore_ascii_case(slot) || path.starts_with('$') {
        return None;
    }
    let (base, tail) = path.rsplit_once('_')?;
    let name = base.rsplit(['/', '\\']).next()?;
    let (role, _) = tail.split_once('.')?;
    (role.eq_ignore_ascii_case(suffix)
        && name.split('_').any(|part| part.eq_ignore_ascii_case("pom")))
    .then_some(base)
}

impl Material {
    /// Returns whether the material is a parallax relief decal: a `MeshDecal` with
    /// `PARALLAX_OCCLUSION_MAPPING` in its generation mask and a displacement map (`_displ`),
    /// whose diffuse colour is white, which no tint mode colours (`ETintModeType` 0 or missing)
    /// and whose diffuse map holds no colour of its own.
    ///
    /// The diffuse map of such a decal is the white mask of the groove the displacement map cuts,
    /// so drawn as colour it paints contour lines the game shows as recesses. A decal with a
    /// colour of its own, a tint mode or a coloured diffuse map (buttons, stitching) keeps its
    /// colour. A diffuse map that was not checked, see [`Self::diffuse_map_is_grey`], counts as
    /// grey.
    #[must_use]
    pub fn is_relief_decal(&self) -> bool {
        self.is_relief_decal_candidate() && self.diffuse_map_is_grey != Some(false)
    }

    pub(crate) fn is_relief_decal_candidate(&self) -> bool {
        self.shader.eq_ignore_ascii_case("MeshDecal") && self.has_relief_mask()
    }

    /// Returns whether an Illum overlay supplies only a neutral relief mask.
    #[must_use]
    pub fn is_illum_relief_decal(&self) -> bool {
        self.is_illum_relief_candidate()
            && self
                .diffuse_map_is_grey
                .unwrap_or_else(|| self.has_relief_mask())
    }

    fn is_illum_relief_candidate(&self) -> bool {
        self.shader.eq_ignore_ascii_case("Illum")
            && self.string_gen_mask.split('%').any(|flag| flag == "DECAL")
            && (self.has_relief_mask() || self.has_masked_normal())
    }

    fn has_masked_normal(&self) -> bool {
        let mut flags = self.string_gen_mask.split('%');
        self.alpha_test > 0.0
            && flags.clone().any(|flag| flag == "DECAL_OPACITY_MAP")
            && flags.any(|flag| flag == "NORMAL_MAP")
            && self
                .public_param("DecalDiffuseOpacity")
                .is_some_and(|[opacity, ..]| {
                    (opacity > 0.0 && opacity < 1.0)
                        || (matches!(opacity, 1.0) && self.has_paired_pom_maps())
                })
            && self.palette.is_none()
            && !self.tinted
            && self.neutral_diffuse()
    }

    fn has_paired_pom_maps(&self) -> bool {
        if !self.layers.is_empty()
            || !matches!(self.public_param("DecalAlphaMult"), Some([1.0, ..]))
        {
            return false;
        }
        let mut parallax = false;
        let mut specular = false;
        for flag in self.string_gen_mask.split('%') {
            match flag {
                "PARALLAX_OCCLUSION_MAPPING" => parallax = true,
                "SPECULAR_MAP" => specular = true,
                "" | "DECAL" | "DECAL_OPACITY_MAP" | "VERTCOLORS" | "USE_DAMAGE_MAP"
                | "NORMAL_MAP" => {}
                _ => return false,
            }
        }
        if specular != parallax || self.textures.len() != 2 + usize::from(specular) {
            return false;
        }
        let atlas = |slot, suffix| {
            self.textures
                .iter()
                .find_map(|map| pom_atlas(map, slot, suffix))
        };
        let Some(base) = atlas("TexSlot2", "ddna") else {
            return false;
        };
        if specular
            && !self
                .public_param("PomDisplacement")
                .is_some_and(|[depth, ..]| depth > 0.0)
        {
            return false;
        }
        if let Some(diffuse) = atlas(DIFFUSE_SLOT, "diff") {
            return diffuse.eq_ignore_ascii_case(base)
                && (!specular
                    || atlas("TexSlot4", "spec")
                        .is_some_and(|path| path.eq_ignore_ascii_case(base)));
        }
        // A bare POM atlas shares its normal map stem and takes reflectance from the substrate.
        specular
            && self.diffuse_file().is_some_and(|file| {
                let path = file.trim();
                texture_suffix(path).eq_ignore_ascii_case("pom")
                    && path
                        .rsplit_once('.')
                        .is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(base))
            })
            && self.textures.iter().any(|map| {
                map.map.eq_ignore_ascii_case("TexSlot4")
                    && !map.file.trim().starts_with('$')
                    && texture_suffix(map.file.trim()).eq_ignore_ascii_case("spec")
            })
    }

    fn neutral_diffuse(&self) -> bool {
        self.diffuse.iter().all(|channel| *channel >= WHITE_FROM)
            && self
                .public_param("ETintModeType")
                .is_none_or(|mode| mode[0] == 0.0)
    }

    fn has_relief_mask(&self) -> bool {
        self.string_gen_mask.split('%').any(|flag| {
            flag == "PARALLAX_OCCLUSION_MAPPING"
                || (flag == "DISPLACEMENT_MAPPING" && self.shader.eq_ignore_ascii_case("Illum"))
        }) && self.neutral_diffuse()
            && self.textures.iter().any(|texture| {
                let suffix = texture_suffix(&texture.file);
                suffix.eq_ignore_ascii_case("displ") || suffix.eq_ignore_ascii_case("disp")
            })
    }

    fn diffuse_file(&self) -> Option<&str> {
        self.textures
            .iter()
            .find(|texture| texture.map.eq_ignore_ascii_case(DIFFUSE_SLOT))
            .map(|texture| texture.file.as_str())
    }
}

/// Asks `companions` whether the diffuse map of each relief-decal candidate of `library` is grey.
pub(crate) fn check_diffuse_maps(
    library: &mut MaterialLibrary,
    companions: &mut dyn CompanionResolver,
) {
    for material in &mut library.materials {
        if (material.is_relief_decal_candidate() || material.is_illum_relief_candidate())
            && let Some(file) = material.diffuse_file()
        {
            material.diffuse_map_is_grey = companions.texture_is_grey(file);
        }
    }
}
