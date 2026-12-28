// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::hash_map::Entry;

use p4kx_gltf::{DrawnMaterial, TextureLoader, texture_path};
use p4kx_model::{Material, TextureSlot};

use crate::TextureUse;
use crate::roles::{classify_in, has_smoothness};
use crate::texture_encoding::TextureMode;
use crate::textures::Wanted;

use super::{Collected, Refused};

pub(super) fn split_source<'a>(
    material: &Material,
    drawn: Option<&mut DrawnMaterial>,
    loader: &'a dyn TextureLoader,
    context: &'a crate::PackageWriteContext<'_>,
) -> Option<&'a dyn TextureLoader> {
    let explicit = material.textures.iter().any(|slot| {
        classify_in(material, &slot.map, &slot.file) == TextureUse::Gloss
            && texture_path(&slot.file).is_some()
    });
    if explicit {
        return None;
    }
    let loader = context.texture_source.map_or(loader, |source| source);
    if let Some(normal) = drawn.and_then(|d| d.normal.as_mut()) {
        normal.gloss = normal.gloss || loader.has_split_alpha(&normal.path);
    }
    Some(loader)
}

impl Collected {
    pub(super) fn want_textures(
        &mut self,
        material: &Material,
        drawn: Option<&DrawnMaterial>,
        emission: Option<&crate::PackageMaterialEmission>,
        split: Option<&dyn TextureLoader>,
    ) -> Vec<Option<usize>> {
        let display = material.display_emission_map();
        material
            .textures
            .iter()
            .map(|slot| {
                let Some(path) = texture_path(&slot.file) else {
                    if !slot.file.trim_start().starts_with('$') {
                        self.refused.push(Refused {
                            file: slot.file.clone(),
                            material: material.name.clone(),
                        });
                    }
                    return None;
                };
                if is_secondary_diffuse(material, slot)
                    || display.is_some_and(|texture| std::ptr::eq(texture, slot))
                    || emission
                        .and_then(|source| source.preview.as_ref())
                        .is_some_and(|source| source.matches(&slot.map, &slot.file))
                {
                    return Some(self.want(&path, &slot.file, TextureMode::Colour, &material.name));
                }
                let role = classify_in(material, &slot.map, &slot.file);
                if role == TextureUse::Other
                    && material.shader.eq_ignore_ascii_case("Layer")
                    && slot.is_layer_reflectance(false)
                {
                    return Some(self.want(
                        &path,
                        &slot.file,
                        TextureMode::Specular,
                        &material.name,
                    ));
                }
                let mode = drawn
                    .and_then(|drawn| drawn_mode(drawn, &path, role))
                    .unwrap_or_else(|| {
                        let smoothness = has_smoothness(&slot.file)
                            || (role == TextureUse::Normal
                                && (slot.map.eq_ignore_ascii_case("TexSlot2")
                                    || slot.map.eq_ignore_ascii_case("TexSlot3"))
                                && split.is_some_and(|loader| loader.has_split_alpha(&path)));
                        TextureMode::of(role, smoothness)
                    });
                Some(self.want(&path, &slot.file, mode, &material.name))
            })
            .collect()
    }

    pub(super) fn want_drawn(&mut self, drawn: &DrawnMaterial) {
        for (texture, role) in [
            (drawn.diffuse.as_ref(), TextureUse::Diffuse),
            (drawn.normal.as_ref(), TextureUse::Normal),
            (drawn.specular.as_ref(), TextureUse::Specular),
        ] {
            if let Some(file) = texture {
                self.want(
                    &file.path,
                    &file.file,
                    TextureMode::drawn(file, role),
                    &drawn.name,
                );
            }
        }
    }

    pub(crate) fn want(
        &mut self,
        path: &str,
        file: &str,
        mode: TextureMode,
        material: &str,
    ) -> usize {
        let identity = (path.to_ascii_lowercase(), mode);
        let vacant = match self.index_of.entry(identity) {
            Entry::Occupied(entry) => return *entry.get(),
            Entry::Vacant(entry) => entry,
        };
        let position = self.wanted.len();
        vacant.insert(position);
        self.wanted.push(Wanted {
            path: path.to_owned(),
            file: file.to_owned(),
            material: material.to_owned(),
            mode,
        });
        position
    }
}

fn is_secondary_diffuse(material: &Material, slot: &TextureSlot) -> bool {
    slot.map.eq_ignore_ascii_case("TexSlot9")
        && material.shader.eq_ignore_ascii_case("Illum")
        && material.layers.is_empty()
        && material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "BLENDLAYER")
        && p4kx_model::texture_suffix(slot.file.trim()).eq_ignore_ascii_case("diff")
}

fn drawn_mode(drawn: &DrawnMaterial, path: &str, role: TextureUse) -> Option<TextureMode> {
    let role_for = |file: &p4kx_gltf::TextureFile, role| {
        file.path
            .eq_ignore_ascii_case(path)
            .then(|| TextureMode::drawn(file, role))
    };
    match role {
        TextureUse::Diffuse | TextureUse::Mask | TextureUse::Stencil => drawn
            .diffuse
            .as_ref()
            .and_then(|file| role_for(file, TextureUse::Diffuse)),
        TextureUse::Normal => drawn
            .normal
            .as_ref()
            .and_then(|file| role_for(file, TextureUse::Normal)),
        TextureUse::Specular => drawn
            .specular
            .as_ref()
            .and_then(|file| role_for(file, TextureUse::Specular)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Collected, TextureMode};
    use p4kx_model::MaterialLibrary;

    #[test]
    fn illum_blend_has_a_colour_tile_only_for_a_declared_secondary_diffuse()
    -> Result<(), Box<dyn std::error::Error>> {
        let layer = r#"<MatLayers><Layer Name="paint" Path="a/paint.mtl"/></MatLayers>"#;
        for (shader, flags, suffix, layers, expected) in [
            (
                "iLLum",
                "%A%BLENDLAYER%B",
                "DIFF_01",
                "",
                TextureMode::Colour,
            ),
            ("Illum", "%BLENDLAYER", "mask", "", TextureMode::Data),
            ("Illum", "%BLENDLAYER_EXTRA", "diff", "", TextureMode::Data),
            ("Illum", "%BLENDLAYER", "diff", layer, TextureMode::Data),
            ("HardSurface", "%BLENDLAYER", "diff", "", TextureMode::Data),
        ] {
            let xml = format!(
                r#"<Material Shader="{shader}" StringGenMask="{flags}"><Textures>
                <Texture Map="texslot9" File="objects/paint_{suffix}.tif"/>
                </Textures>{layers}</Material>"#
            );
            let library = MaterialLibrary::parse("paint", xml.as_bytes())?;
            let material = library.materials.first().ok_or("paint")?;
            let mut collected = Collected::default();
            assert_eq!(
                collected.want_textures(material, None, None, None),
                [Some(0)]
            );
            assert_eq!(
                collected.wanted.first().ok_or("image")?.mode,
                expected,
                "{xml}"
            );
        }
        Ok(())
    }

    #[test]
    fn illum_blend_keeps_distinct_colours_independent_of_slot_order()
    -> Result<(), Box<dyn std::error::Error>> {
        let primary = r#"<Texture Map="TexSlot1" File="objects/base_diff.tif"/>"#;
        let secondary = r#"<Texture Map="TexSlot9" File="objects/coat_diff.tif"/>"#;
        for (first, second) in [(primary, secondary), (secondary, primary)] {
            let xml = format!(
                r#"<Material Shader="Illum" StringGenMask="%BLENDLAYER">
                <Textures>{first}{second}</Textures></Material>"#
            );
            let library = MaterialLibrary::parse("paint", xml.as_bytes())?;
            let material = library.materials.first().ok_or("paint")?;
            let mut collected = Collected::default();
            assert_eq!(
                collected.want_textures(material, None, None, None),
                [Some(0), Some(1)]
            );
            assert!(
                collected
                    .wanted
                    .iter()
                    .all(|tile| tile.mode == TextureMode::Colour)
            );
        }
        Ok(())
    }

    #[test]
    fn reflection_tiles_retain_their_declared_transfer_only_on_layer_slots()
    -> Result<(), Box<dyn std::error::Error>> {
        for (shader, slot, suffix, expected) in [
            ("Layer", "TexSlot6", "SPEC_COLORED", TextureMode::Specular),
            ("Layer", "TexSlot6", "specular", TextureMode::Specular),
            ("Layer", "TexSlot7", "spec_colored", TextureMode::Data),
            ("Layer", "TexSlot6", "mask_colored", TextureMode::Data),
            ("Illum", "TexSlot6", "spec_colored", TextureMode::Data),
        ] {
            let xml = format!(
                r#"<Material Shader="{shader}"><Textures>
                <Texture Map="{slot}" File="objects/trim_{suffix}.tif"/>
                </Textures></Material>"#
            );
            let library = MaterialLibrary::parse("layer", xml.as_bytes())?;
            let material = library.materials.first().ok_or("tile")?;
            let mut collected = Collected::default();
            let positions = collected.want_textures(material, None, None, None);
            assert_eq!(positions, [Some(0)]);
            assert_eq!(collected.wanted.first().ok_or("image")?.mode, expected);
        }
        Ok(())
    }
}
