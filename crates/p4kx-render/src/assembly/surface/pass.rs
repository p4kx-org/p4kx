// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::PreviewLighting;
use p4kx_extraction::model::{Material, PaletteSlot};
use p4kx_settings::ModelMaterials;

/// Selects the lighting and depth state shared by a draw group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SurfacePass {
    Opaque,
    Metal,
    Coated,
    Tinted,
    Cutout,
    Translucent,
    BlendedTexture,
    RefractivePane,
    TintedPane,
    GlassFilm,
}

impl SurfacePass {
    pub(crate) const fn is_translucent(self) -> bool {
        matches!(
            self,
            Self::Translucent
                | Self::BlendedTexture
                | Self::RefractivePane
                | Self::TintedPane
                | Self::GlassFilm
        )
    }

    pub(crate) const fn requires_texture(self) -> bool {
        matches!(self, Self::Cutout | Self::BlendedTexture)
    }

    pub(crate) const fn uses_vertex_tints(self) -> bool {
        matches!(self, Self::Tinted | Self::GlassFilm)
    }
}

pub(super) fn is_masked_mesh_decal(material: &Material) -> bool {
    const FLAGS: [&str; 3] = ["DIFFUSE_MAP", "VERTDATA", "USE_DAMAGE_MAP"];
    let mut flags = material
        .string_gen_mask
        .split('%')
        .filter(|flag| !flag.is_empty());
    material.shader.eq_ignore_ascii_case("MeshDecal")
        && material.alpha_test > 0.0
        && material.glow == 0.0
        && material.layers.is_empty()
        && FLAGS
            .iter()
            .all(|required| flags.clone().any(|flag| flag == *required))
        && flags.all(|flag| FLAGS.contains(&flag))
        && material.has_diffuse_map()
        && material
            .public_param("DecalDiffuseOpacity")
            .is_none_or(|value| value[0] > 0.0)
}

pub(super) fn for_material(material: &Material, mode: ModelMaterials) -> (SurfacePass, f32) {
    let opacity = material.opacity.clamp(0.0, 1.0);
    let masked = material.alpha_test > 0.0 && !material.is_transparent_effect();
    let alpha = if material.is_glass() {
        material.glass_opacity(opacity)
    } else if masked {
        1.0
    } else {
        opacity
    };
    if is_palette_film(material) {
        (SurfacePass::GlassFilm, alpha)
    } else if let Some(reflectance) = material.tinted_pane_reflectance() {
        (SurfacePass::TintedPane, reflectance)
    } else if material.is_clear_refractive_pane() {
        (SurfacePass::RefractivePane, alpha)
    } else if alpha < 1.0 {
        let mapped = mode == ModelMaterials::Textures
            && (material.is_transparent_effect() || material.shader.eq_ignore_ascii_case("UIMesh"))
            && material.alpha_test == 0.0
            && material.layers.is_empty()
            && material.has_diffuse_map();
        if mapped {
            (SurfacePass::BlendedTexture, alpha)
        } else {
            (SurfacePass::Translucent, alpha)
        }
    } else if material.uses_wear_vertex_colours() {
        (SurfacePass::Tinted, alpha)
    } else {
        match p4kx_extraction::preview_lighting(material) {
            PreviewLighting::Diffuse => (SurfacePass::Opaque, alpha),
            PreviewLighting::Metal => (SurfacePass::Metal, alpha),
            PreviewLighting::Coated(reflectance) => (SurfacePass::Coated, reflectance),
        }
    }
}

fn is_palette_film(material: &Material) -> bool {
    let mut flags = material.string_gen_mask.split('%');
    material.is_glass()
        && material.palette == Some(PaletteSlot::Glass)
        && material.tinted
        && material.diffuse.iter().any(|&value| value < 1.0)
        && material.tints_by_vertex_colours()
        && flags.clone().any(|flag| flag == "THIN_FILM")
        && flags.clone().any(|flag| flag == "USE_TINT_PALETTE")
        && !flags.any(|flag| flag == "REFRACTION")
        && material.alpha_test == 0.0
        && material.opacity >= 1.0
        && !material.has_diffuse_map()
        && material
            .public_param("ThinFilmStrength")
            .is_some_and(|value| value[0] > 0.0)
        && material
            .public_param("GlassTintStrength")
            .is_none_or(|value| value[0] >= 1.0)
}
