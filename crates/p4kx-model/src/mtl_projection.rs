// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Classifies surfaces with no static image and effects that require alpha coverage.

use crate::{Material, PaletteSlot, TextureRole};

const GLASS_ALPHA: f32 = 0.3;
const PARTICLE_LIBRARY: &str =
    "objects/vfx/mesheffects/particle_transparent_meshes/fx_transparent_material.mtl";

impl Material {
    /// Returns whether an effect or empty projection contributes no static surface.
    #[must_use]
    pub fn is_static_overlay(&self, library_path: &str) -> bool {
        // Opacity bounds coverage even when every texture sample is opaque.
        let clipped =
            self.is_transparent_effect() && self.opacity < self.alpha_test.clamp(0.0, 1.0);
        clipped
            || library_path.eq_ignore_ascii_case(PARTICLE_LIBRARY)
            || self.is_projected_ui()
            || self.is_illum_relief_decal()
            || self.is_empty_livery()
    }

    /// Returns whether an unconfigured livery slot has no image, tint or illumination.
    #[must_use]
    pub fn is_empty_livery(&self) -> bool {
        if !self.shader.eq_ignore_ascii_case("Illum")
            || !self.textures.is_empty()
            || !self.layers.is_empty()
            || self.palette.is_some()
            || self.tinted
            || self.diffuse.iter().any(|&value| value < 1.0)
            || self.emissive.iter().any(|&value| value > 0.0)
        {
            return false;
        }
        let mut flags = self.string_gen_mask.split('%');
        if flags.clone().any(|flag| flag == "DECAL")
            && (flags.clone().any(|flag| flag == "DECAL_OPACITY_MAP")
                || flags.any(|flag| flag == "VERTCOLORS")
                    && self.specular.iter().all(|&channel| channel >= 1.0))
        {
            return true;
        }
        self.string_gen_mask.is_empty()
            && self.surface_type.is_empty()
            && self.specular.iter().all(|&value| value <= 0.0)
            && (self
                .name
                .split('_')
                .any(|word| word.eq_ignore_ascii_case("decal"))
                || self.is_unassigned_slot())
    }

    fn is_unassigned_slot(&self) -> bool {
        self.name.strip_prefix("free_slot").is_some_and(|number| {
            number.len() == 2 && number.bytes().all(|byte| byte.is_ascii_digit())
        }) && self.glow == 0.0
            && self.alpha_test == 0.0
            && self.decal_colours.is_none()
            && matches!(self.public_params.as_slice(), [(key, value)] if key == "AlphaGlowCutoff" && value == "0")
    }

    /// Returns whether the Illum decal requires an alpha mask for its shape.
    #[must_use]
    pub fn is_masked_illum_decal(&self) -> bool {
        let mut flags = self.string_gen_mask.split('%');
        self.shader.eq_ignore_ascii_case("Illum")
            && self.alpha_test > 0.0
            && flags.clone().any(|flag| flag == "DECAL")
            && (flags.any(|flag| matches!(flag, "DECAL_OPACITY_MAP" | "DISPLACEMENT_MAPPING"))
                || self.is_parallax_overlay()
                || self.is_masked_stain()
                || self.paired_marking_opacity().is_some())
    }

    fn is_parallax_overlay(&self) -> bool {
        let mut flags = self.string_gen_mask.split('%');
        // The blended relief shares its colour and height maps with a specular surface.
        flags
            .clone()
            .any(|flag| flag == "PARALLAX_OCCLUSION_MAPPING")
            && !flags.any(|flag| flag == "SPECULAR_MAP")
            && self.palette.is_none()
            && !self.tinted
            && self.diffuse.iter().all(|&channel| channel <= 0.0)
            && self.specular.iter().all(|&channel| channel >= 1.0)
            && self.has_diffuse_map()
            && self
                .file_roles()
                .any(|role| role == TextureRole::Displacement)
    }

    /// Returns the authored opacity multiplier of a masked Illum decal.
    #[must_use]
    pub fn masked_decal_opacity(&self) -> Option<f32> {
        if !self.is_masked_illum_decal() || self.alpha_test > 1.0 {
            return None;
        }
        self.diffuse_decal_opacity()
            .or_else(|| self.paired_marking_opacity())
    }

    /// Returns the opacity factor of an Illum decal with continuous image coverage.
    #[must_use]
    pub fn blended_decal_opacity(&self) -> Option<f32> {
        if self.alpha_test != 0.0
            || !self.shader.eq_ignore_ascii_case("Illum")
            || self.glow != 0.0
            || self.emissive.iter().any(|&channel| channel != 0.0)
        {
            return None;
        }
        if self.uses_illum_decal_map() {
            return Some(self.opacity);
        }
        let mut flags = self.string_gen_mask.split('%');
        if !flags.clone().any(|flag| flag == "DECAL")
            || !flags.any(|flag| flag == "DECAL_OPACITY_MAP")
        {
            return None;
        }
        self.diffuse_decal_opacity()
    }

    fn diffuse_decal_opacity(&self) -> Option<f32> {
        if !self.layers.is_empty() || !self.has_diffuse_map() {
            return None;
        }
        let mut normal_map = false;
        for flag in self.string_gen_mask.split('%') {
            match flag {
                "" | "DECAL" | "DECAL_OPACITY_MAP" | "VERTCOLORS" | "USE_DAMAGE_MAP" => {}
                "NORMAL_MAP" if self.alpha_test == 0.0 => normal_map = true,
                _ => return None,
            }
        }
        let supported = if normal_map {
            self.has_paired_decal_maps()
        } else {
            self.textures.len() == 1
        };
        if !supported {
            return None;
        }
        self.decal_scale()
    }

    pub(crate) fn decal_scale(&self) -> Option<f32> {
        let [factor, ..] = self.public_param("DecalDiffuseOpacity")?;
        (factor > 0.0 && factor <= 1.0).then(|| factor * self.opacity.clamp(0.0, 1.0))
    }

    /// Returns whether the effect clips the product of texture alpha and material opacity.
    #[must_use]
    pub fn is_transparent_effect(&self) -> bool {
        self.shader.eq_ignore_ascii_case("VFX_Transparent")
    }

    /// Returns whether this is a one-sided, clear refractive pane without a coverage mask.
    #[must_use]
    pub fn is_clear_refractive_pane(&self) -> bool {
        if !self.is_glass()
            || !self.surface_type.eq_ignore_ascii_case("glass_thin")
            || self.flags.two_sided()
            || self.opacity <= 0.0
            || self.alpha_test != 0.0
            || self.has_diffuse_map()
            || !self.layers.is_empty()
            || self.reads_vertex_colours()
            || self.emissive.iter().any(|&channel| channel > 0.0)
            || self
                .public_param("RefractionGloss")
                .is_none_or(|[gloss, ..]| gloss.to_bits() != 1.0_f32.to_bits())
        {
            return false;
        }
        let mut refractive = false;
        for flag in self.string_gen_mask.split('%') {
            match flag {
                "REFRACTION" => refractive = true,
                ""
                | "DIRT"
                | "NORMAL_MAP"
                | "PER_VERTEX_CURVATURE"
                | "SCREENSPACE_LIGHTING"
                | "SECOND_UVS"
                | "SURFACE_WATER_RTT"
                | "THIN_FILM"
                | "USE_TINT_PALETTE"
                | "DEPTH_PASS"
                | "USE_DAMAGE_MAP" => {}
                _ => return false,
            }
        }
        refractive
    }

    /// Returns the reflected share for a fully covered pane transmitting a bound glass tint.
    #[must_use]
    pub fn tinted_pane_reflectance(&self) -> Option<f32> {
        if self.palette != Some(PaletteSlot::Glass)
            || !self.tinted
            || self.opacity.to_bits() != 1.0_f32.to_bits()
            || self.public_param("GlassTintStrength")?[0].to_bits() != 1.0_f32.to_bits()
            || !self.diffuse.iter().all(|c| (0.0..=1.0).contains(c))
            || self.diffuse.iter().all(|&c| c >= 1.0)
            || !self.is_clear_refractive_pane()
            || self.file_roles().any(|role| role == TextureRole::Mask)
        {
            return None;
        }
        let reflectance = self.specular.into_iter().fold(0.0, f32::max);
        (0.0..1.0).contains(&reflectance).then_some(reflectance)
    }

    /// Limits the visible contribution of a transparent pane to its reflective share.
    #[must_use]
    pub fn glass_opacity(&self, opacity: f32) -> f32 {
        let alpha = opacity.min(GLASS_ALPHA);
        // Clear refractive panes transmit their background. Only the reflected share adds light.
        if self.diffuse.iter().all(|&channel| channel >= 1.0)
            && self
                .string_gen_mask
                .split('%')
                .any(|flag| flag == "REFRACTION")
            && !self.has_diffuse_map()
        {
            let reflectance = self.specular.into_iter().fold(0.0, f32::max);
            if reflectance > 0.0 {
                return alpha.min(reflectance);
            }
        }
        alpha
    }
}
