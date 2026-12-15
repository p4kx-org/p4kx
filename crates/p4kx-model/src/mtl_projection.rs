// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Classifies surfaces with no static image and effects that require alpha coverage.

use crate::{Material, TextureRole};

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
            && self
                .name
                .split('_')
                .any(|word| word.eq_ignore_ascii_case("decal"))
    }

    /// Returns whether the Illum decal requires an alpha mask for its shape.
    #[must_use]
    pub fn is_masked_illum_decal(&self) -> bool {
        let mut flags = self.string_gen_mask.split('%');
        self.shader.eq_ignore_ascii_case("Illum")
            && self.alpha_test > 0.0
            && flags.clone().any(|flag| flag == "DECAL")
            && (flags.any(|flag| matches!(flag, "DECAL_OPACITY_MAP" | "DISPLACEMENT_MAPPING"))
                || self.is_parallax_overlay())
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

    /// Returns whether the effect clips the product of texture alpha and material opacity.
    #[must_use]
    pub fn is_transparent_effect(&self) -> bool {
        self.shader.eq_ignore_ascii_case("VFX_Transparent")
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
