// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use gltf_json as json;
use json::Index;
use p4kx_model::Material;

use crate::layer_fallback::IntactBase;
use crate::texture_plan::{BaseColour, SlotImages};

/// The glTF textures a material is drawn with, besides its plain colours.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MaterialTextures {
    pub(crate) sampled_colour: Option<[f32; 3]>,
    pub(crate) intact_base: Option<[f32; 3]>,
    pub(crate) primary_roughness: Option<f32>,
    pub(crate) base: Option<(Index<json::Texture>, BaseColour)>,
    pub(crate) minimum_alpha: Option<u8>,
    pub(crate) emissive: Option<Index<json::Texture>>,
    /// The normal texture.
    pub(crate) normal: Option<Index<json::Texture>>,
    /// The metallic-roughness texture and whether it carries the roughness and the metalness; a
    /// channel it lacks keeps the plain value.
    pub(crate) metallic_roughness: Option<(Index<json::Texture>, bool, bool)>,
    /// The sRGB map of the dielectric normal-incidence reflectance scale.
    pub(crate) specular_colour: Option<Index<json::Texture>>,
}

impl MaterialTextures {
    pub(crate) fn base_source(&self) -> Option<BaseColour> {
        self.base.map(|(_, colour)| colour).or_else(|| {
            (self.normal.is_some() || self.metallic_roughness.is_some())
                .then_some(BaseColour::Material)
        })
    }

    pub(crate) fn base_colour(&self, material: &Material, shade: &crate::Shading) -> [f32; 3] {
        match self.base {
            Some((_, BaseColour::Baked | BaseColour::Layered)) => [1.0; 3],
            Some((_, BaseColour::Reflection)) => shade.specular.map(|value| value.clamp(0.0, 1.0)),
            Some((_, BaseColour::Material)) => shade.colour,
            None => self
                .intact_base
                .or(self.sampled_colour)
                .unwrap_or_else(|| shade.flat_colour(material)),
        }
    }

    pub(crate) fn resolve(
        material: &Material,
        images: SlotImages,
        image_textures: &[Index<json::Texture>],
    ) -> Self {
        let texture = |image: usize| image_textures.get(image).copied();
        let intact_base = images
            .intact_base
            .filter(|_| IntactBase::unpainted_trim(material));
        Self {
            sampled_colour: images.sampled_colour,
            intact_base,
            primary_roughness: intact_base.and(images.primary_roughness),
            minimum_alpha: images.base.and_then(|base| base.minimum_alpha),
            base: images
                .base
                .and_then(|base| Some((texture(base.image)?, base.colour))),
            emissive: images.emissive.and_then(texture),
            normal: images.normal.and_then(texture),
            metallic_roughness: images.metallic_roughness.and_then(|packed| {
                Some((texture(packed.image)?, packed.roughness, packed.metallic))
            }),
            specular_colour: images.specular_colour.and_then(texture),
        }
    }
}
