// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The one rule for which materials read the vertex colours of their mesh.

use crate::mtl_roles::TextureRole;
use crate::{DIFFUSE_SLOT, Material};

const PER_VERTEX_TINT: &str = "PER_VERTEX_TINT";

impl Material {
    /// Reports vertex colour use for the Blender package, including layer shares.
    #[must_use]
    pub fn reads_vertex_colours(&self) -> bool {
        self.tints_by_vertex_colours() || self.shares_layers_by_vertex_colours()
    }

    /// Returns whether glass or a wear texture multiplies its base colour by vertex RGB.
    #[must_use]
    pub fn tints_by_vertex_colours(&self) -> bool {
        (self.is_glass()
            && self
                .string_gen_mask
                .split('%')
                .any(|flag| flag == PER_VERTEX_TINT))
            || self.uses_wear_vertex_colours()
    }

    /// A neutral wear map modulates painted Illum vertices when no other mask consumes RGB.
    #[must_use]
    pub fn uses_wear_vertex_colours(&self) -> bool {
        if !self.shader.eq_ignore_ascii_case("Illum")
            || self.tinted
            || self.palette.is_some()
            || !self.layers.is_empty()
            || self.diffuse.iter().any(|&value| value < 1.0)
        {
            return false;
        }
        let mut flags = self
            .string_gen_mask
            .split('%')
            .filter(|flag| !flag.is_empty());
        flags.clone().any(|flag| flag == "VERTCOLORS")
            && flags.all(|flag| matches!(flag, "NORMAL_MAP" | "VERTCOLORS"))
            && self.textures.iter().any(|slot| {
                slot.map == DIFFUSE_SLOT
                    && slot
                        .file
                        .split(['/', '\\'])
                        .any(|dir| dir.eq_ignore_ascii_case("grunge"))
            })
    }

    /// Returns whether the vertex colours are the shares of the layers of the material: a layered
    /// surface without a blend map. They are no colour; a viewer that multiplies them into the
    /// base colour tints the surface. Excludes glass, so no material both tints and shares.
    #[must_use]
    pub fn shares_layers_by_vertex_colours(&self) -> bool {
        !self.is_glass() && self.is_surface_shader() && self.blends_layers_by_vertex_colours()
    }

    /// Returns whether at least one layer is blended over a base without a blend map: the layers
    /// after the first, plus the first too when the material has a diffuse map of its own.
    fn blends_layers_by_vertex_colours(&self) -> bool {
        let has_role =
            |wanted: &[TextureRole]| self.file_roles().any(|role| wanted.contains(&role));
        let blend_map = has_role(&[TextureRole::Blend, TextureRole::Mask]);
        let base = usize::from(has_role(&[TextureRole::Diffuse]));
        !blend_map && self.layers.len() + base >= 2
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use crate::{Material, MaterialLibrary};

    type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn reads(shader: &str, mask: &str, textures: &[(&str, &str)], layers: usize) -> Result<bool> {
        Ok(material(shader, mask, textures, layers)?.reads_vertex_colours())
    }

    fn material(
        shader: &str,
        mask: &str,
        textures: &[(&str, &str)],
        layers: usize,
    ) -> Result<Material> {
        let mut slots = String::new();
        for (slot, file) in textures {
            write!(slots, r#"<Texture Map="{slot}" File="{file}"/>"#)?;
        }
        let mut layer_list = String::new();
        for at in 0..layers {
            let number = at + 1;
            write!(
                layer_list,
                r#"<Layer Name="BaseLayer{number}" Path="a/l{at}.mtl"/>"#
            )?;
        }
        let xml = format!(
            r#"<Material><SubMaterials><Material Name="m" Shader="{shader}" StringGenMask="{mask}">
            <Textures>{slots}</Textures><MatLayers>{layer_list}</MatLayers></Material></SubMaterials></Material>"#
        );
        let library = MaterialLibrary::parse("a", xml.as_bytes())?;
        Ok(library.materials.into_iter().next().ok_or("a material")?)
    }

    #[test]
    fn only_tinted_glass_takes_them_as_its_colour() -> Result {
        let tint = |shader: &str, mask: &str, layers| -> Result<(bool, bool)> {
            let found = material(shader, mask, &[], layers)?;
            Ok((
                found.tints_by_vertex_colours(),
                found.shares_layers_by_vertex_colours(),
            ))
        };
        assert_eq!(tint("GlassPBR", "%PER_VERTEX_TINT", 0)?, (true, false));
        assert_eq!(tint("GlassPBR", "", 0)?, (false, false));
        assert_eq!(tint("HardSurface", "", 2)?, (false, true));
        assert_eq!(tint("HardSurface", "%PER_VERTEX_TINT", 2)?, (false, true));
        assert_eq!(tint("HardSurface", "", 1)?, (false, false));
        Ok(())
    }

    #[test]
    fn glass_reads_them_with_per_vertex_tint_only() -> Result {
        assert!(reads("GlassPBR", "%NORMAL_MAP%PER_VERTEX_TINT", &[], 0)?);
        assert!(!reads("GlassPBR", "%NORMAL_MAP", &[], 0)?);
        assert!(!reads("GlassPBR", "%NOT_PER_VERTEX_TINT_AT_ALL", &[], 0)?);
        Ok(())
    }

    #[test]
    fn declared_blendmap_files_replace_vertex_shares_only_in_the_blend_slot() -> Result {
        let shader = "LayerBlend_V2";
        let flags = "%NORMAL_MAP%BLEND_MAP";
        let slot = "TexSlot12";
        let mask = "generic_blendmap_diff.tif";
        assert!(reads(shader, flags, &[(slot, mask)], 2)?);
        let mut worn = material(shader, flags, &[(slot, mask)], 4)?;
        worn.layers.last_mut().ok_or("fourth layer")?.attributes =
            vec![("Name".into(), "WearLayer1".into())];
        assert!(worn.reads_vertex_colours());
        for file in [
            mask,
            "a/box_plastic_4a_BlendMap.tif",
            "a\\test_BLENDMAP_DIFF.dds",
        ] {
            assert!(!reads(shader, flags, &[(slot, file)], 8)?, "{file}");
        }
        for (kind, features, input, file) in [
            ("HardSurface", flags, slot, mask),
            (shader, "%NO_BLEND_MAP", slot, mask),
            (shader, "%BLEND_MASK", slot, mask),
            (shader, flags, "TexSlot1", mask),
            (shader, flags, slot, "a/white.dds"),
            (shader, flags, slot, "a/notblendmap_diff.dds"),
            (shader, flags, slot, "a/paint_blendmap_detail.dds"),
            (shader, flags, slot, "a/map_blendmap/paint_diff.tif"),
            (shader, flags, slot, "$test_blendmap.tif"),
        ] {
            assert!(
                reads(kind, features, &[(input, file)], 8)?,
                "{kind} {features} {input} {file}"
            );
        }
        Ok(())
    }

    #[test]
    fn every_surface_shader_reads_them_without_a_blend_map() -> Result {
        for shader in [
            "HardSurface",
            "Illum",
            "LayerBlend",
            "LayerBlend_V2",
            "layer",
            "Simple",
        ] {
            assert!(reads(shader, "", &[], 2)?, "{shader}");
            assert!(
                !reads(shader, "", &[("TexSlot8", "a/b_blend.tif")], 2)?,
                "{shader} with a blend map"
            );
            assert!(
                !reads(shader, "", &[("TexSlot9", "a/b_mask.tif")], 2)?,
                "{shader} with a mask map"
            );
        }
        Ok(())
    }

    #[test]
    fn a_surface_needs_a_layer_to_blend() -> Result {
        assert!(!reads("HardSurface", "", &[], 1)?);
        assert!(!reads("HardSurface", "", &[], 0)?);
        assert!(reads(
            "HardSurface",
            "",
            &[("TexSlot1", "a/b_diff.tif")],
            1
        )?);
        assert!(!reads(
            "HardSurface",
            "",
            &[("TexSlot2", "a/b_ddna.tif")],
            1
        )?);
        Ok(())
    }

    #[test]
    fn a_placeholder_is_no_diffuse_map_and_no_blend_map() -> Result {
        assert!(!reads(
            "HardSurface",
            "",
            &[("TexSlot1", "$RenderToTexture")],
            1
        )?);
        assert!(!reads(
            "HardSurface",
            "",
            &[("TexSlot1", "  $TintPaletteDecal")],
            1
        )?);
        assert!(reads("HardSurface", "", &[("TexSlot8", "$b_blend")], 2)?);
        assert!(!reads(
            "HardSurface",
            "",
            &[("TexSlot8", " a/b_blend.tif")],
            2
        )?);
        assert!(reads(
            "HardSurface",
            "",
            &[("TexSlot1", " a/b_diff.tif ")],
            1
        )?);
        Ok(())
    }

    #[test]
    fn other_shaders_never_read_them() -> Result {
        assert!(!reads("MeshDecal", "%PER_VERTEX_TINT", &[], 3)?);
        assert!(!reads("Hologram", "", &[], 3)?);
        assert!(!reads("Glass", "%PER_VERTEX_TINT", &[], 0)?);
        Ok(())
    }
}
