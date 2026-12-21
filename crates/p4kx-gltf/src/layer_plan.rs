// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{DIFFUSE_SLOT, Material, TextureRole as Role};

use crate::shading::preview;
use crate::shading::{Shaded, shaded_layers};
use crate::surface_finish::SurfaceFinish;
use crate::texture_report::TextureRole;
use crate::texture_roles::{Source, canonical, layer_gloss_sources, sources_of};

mod cutout;
mod fingerprint;
mod maps;
pub(crate) mod primary;
pub use self::cutout::uses_layer_cutout;
pub(crate) use self::maps::{
    LayerMap, emission_offset, emission_scale, export_layers, macro_scale,
};
use self::maps::{repeats, selected_specular};

/// The most layers one baked image blends; the others keep out of it.
pub(crate) const MAX_BAKED_LAYERS: usize = 8;

/// The layers at the front of a material that its blend mask chooses between: the first by its
/// red, the second by its green and the third by its blue channel, each above the ones after it,
/// and the fourth where no channel is set.
pub(crate) const BASE_LAYERS: usize = 4;

/// One layer of a layered material as the image bake sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayerPlan {
    pub(crate) cutout: bool,
    pub(crate) gloss: Vec<(Source, [f32; 2])>,
    pub(crate) finish: Option<SurfaceFinish>,
    pub(crate) roughness: f32,
    /// The layer's position in the material's `MatLayers`.
    pub(crate) at: usize,
    /// The share the layer has without a blend mask: by its position and the wear share.
    pub(crate) share: f32,
    /// The layer's diffuse map and how often it repeats over the UVs.
    pub(crate) diffuse: Option<(Source, [f32; 2])>,
    /// The layer's normal map and how often it repeats over the UVs.
    pub(crate) normal: Option<(Source, [f32; 2])>,
    /// The selected child specular map and its UV repeats.
    pub(crate) specular_map: Option<(Source, [f32; 2])>,
    /// Keeps the diffuse tint when the reflection image has a unit scale and cannot be read.
    pub(crate) diffuse_if_unreflected: bool,
    /// The layer's diffuse colour times its tint, which the diffuse map multiplies.
    pub(crate) colour: [f32; 3],
    /// The layer's specular colour, which its colour moves towards by its metalness.
    pub(crate) specular: [f32; 3],
    /// How metallic the layer is: its colour moves towards its specular colour by this much.
    pub(crate) metal: f32,
}

impl LayerPlan {
    /// Returns whether every reflection texel is metallic, even when its luminance is low.
    pub(crate) fn forces_metallic_reflectance(&self) -> bool {
        self.diffuse.is_none() && (preview::black(self.colour) || self.metal >= 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerMaps {
    Diffuse,
    Normal,
    Finish,
}

/// What the images of a layered material are blended of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layered {
    pub(crate) layers: Vec<LayerPlan>,
    /// The blend mask of the material: its red, green and blue channel choose the first three of
    /// the [`BASE_LAYERS`] in that order of precedence, the rest the fourth.
    pub(crate) mask: Option<Source>,
    pub(crate) macro_ao: Option<(Source, [f32; 2])>,
    /// The texture files of the blend mask and the layers that have no safe path, with their role.
    pub(crate) refused: Vec<(TextureRole, String)>,
}

/// Returns the first static blend map selected by the material.
fn mask_of(material: &Material, refused: &mut Vec<(TextureRole, String)>) -> Option<Source> {
    let file = material.textures.iter().find_map(|texture| {
        let file = texture.file.as_str();
        (!file.trim_start().starts_with('$')
            && material.texture_role(&texture.map, file) == Role::Blend)
            .then_some(file)
    })?;
    let source = canonical(file).map(|path| Source {
        path,
        file: file.to_owned(),
        gloss: false,
        opacity: false,
    });
    if source.is_none() {
        refused.push((TextureRole::Diffuse, file.to_owned()));
    }
    source
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerTarget {
    Export,
    Preview,
}

fn plan_of(
    material: &Material,
    target: LayerTarget,
    shaded: &Shaded,
    refused: &mut Vec<(TextureRole, String)>,
) -> Option<LayerPlan> {
    let layer = material.layers.get(shaded.at)?;
    let surface = layer.surface.as_ref()?;
    let mut found = sources_of(&surface.textures, false);
    refused.append(&mut found.refused);
    let tiled = |source: Option<Source>, slot: &str| {
        source.map(|source| {
            let tiling = repeats(layer, &surface.textures, slot);
            (source, tiling)
        })
    };
    let slot_for = |source: &Source| {
        surface
            .textures
            .iter()
            .find(|slot| slot.file == source.file)
            .map_or(DIFFUSE_SLOT, |slot| slot.map.as_str())
    };
    let normal_slot = found.normal.as_ref().map_or(DIFFUSE_SLOT, slot_for);
    let gloss = (if shaded.layer.finish.is_some() {
        layer_gloss_sources(material, &surface.textures, refused)
    } else {
        Vec::new()
    })
    .into_iter()
    .map(|source| {
        let tiling = repeats(layer, &surface.textures, slot_for(&source));
        (source, tiling)
    })
    .collect();
    let cutout = shaded.at == 0 && uses_layer_cutout(material);
    let specular_map = selected_specular(material, layer, surface, target, refused);
    // A zero diffuse multiplier leaves bare metal with only its reflectance, even in dark texels.
    if target == LayerTarget::Preview
        && !cutout
        && specular_map.is_some()
        && preview::black(shaded.layer.diffuse)
        && shaded.layer.metal >= 1.0
    {
        found.diffuse = None;
    }
    Some(LayerPlan {
        cutout,
        gloss,
        finish: shaded.layer.finish,
        roughness: shaded.layer.roughness,
        at: shaded.at,
        share: shaded.share,
        diffuse: tiled(found.diffuse, DIFFUSE_SLOT),
        normal: tiled(found.normal, normal_slot),
        specular_map,
        diffuse_if_unreflected: false,
        colour: shaded.layer.diffuse,
        specular: shaded.layer.specular,
        metal: shaded.layer.metal,
    })
}

/// Returns what the images of `material` are blended of: its layers, whose files were read, that
/// the blend mask or the wear share can give a share, with their textures.
///
/// `None` when the material has no such layer or none of them has a diffuse or a normal map.
pub(crate) fn layered_of(material: &Material) -> Option<Layered> {
    layers_for(material, LayerTarget::Export)
}

fn layers_for(material: &Material, target: LayerTarget) -> Option<Layered> {
    let shaded =
        if target == LayerTarget::Preview || material.shader.eq_ignore_ascii_case("HardSurface") {
            preview::painted_layers(material)
        } else {
            shaded_layers(material)
        }?;
    let mut refused = Vec::new();
    let mask = mask_of(material, &mut refused);
    let mut layers: Vec<LayerPlan> = shaded
        .iter()
        .filter(|layer| layer.share > 0.0 || (mask.is_some() && layer.at < BASE_LAYERS))
        .filter_map(|layer| plan_of(material, target, layer, &mut refused))
        .collect();
    layers.truncate(MAX_BAKED_LAYERS);
    if mask.is_none()
        && let [base] = layers.as_mut_slice()
    {
        base.diffuse_if_unreflected = base.specular_map.is_some()
            && base.diffuse.is_some()
            && preview::white(base.specular)
            && !preview::black(base.colour)
            && crate::shading::unpainted_dark_tile(material);
    }
    if target == LayerTarget::Preview
        && let [base] = layers.as_mut_slice()
        && base.diffuse.is_none()
        && base.specular_map.is_none()
        && let Some((source, scale)) = primary::macro_map(material)
        && scale.to_bits() != 1.0_f32.to_bits()
    {
        // A non-unit macro shades the complete coat, including its metallic contribution.
        base.diffuse = Some((source, [scale; 2]));
        base.colour = preview::painted_shading(material).colour;
        base.metal = 0.0;
    }
    let mapped = layers.iter().any(|layer| {
        layer.diffuse.is_some()
            || layer.specular_map.is_some()
            || layer.normal.is_some()
            || layer.finish.is_some_and(|_| !layer.gloss.is_empty())
    });
    mapped.then_some(Layered {
        layers,
        mask,
        macro_ao: None,
        refused,
    })
}

/// Returns whether the texture export bakes the material's layered colour maps.
#[must_use]
pub fn draws_layer_diffuse(material: &Material) -> bool {
    let source = sources_of(&material.textures, false).diffuse;
    export_layers(material, source.as_ref()).is_some_and(|plan| plan.has_diffuse())
}

/// Selects the base layers for the interactive viewer.
pub(crate) fn preview_layers(material: &Material) -> Option<Layered> {
    if !maps::uses_macro_ao(material) && sources_of(&material.textures, false).diffuse.is_some() {
        return None;
    }
    let mut plan = layers_for(material, LayerTarget::Preview).filter(Layered::has_colour_map)?;
    if maps::uses_macro_ao(material)
        && ((material.layers.len() == 2 && plan.cutout())
            || primary::weathered_panel(material)
            || primary::polished(material, &plan.layers))
    {
        plan.macro_ao = Some(
            if let Some(own) = sources_of(&material.textures, false).diffuse {
                let scale = macro_scale(material, &own)?;
                (own, [scale; 2])
            } else {
                maps::dedicated_ao(material)?
            },
        );
    }
    Some(plan)
}

impl Layered {
    pub(crate) fn cutout(&self) -> bool {
        self.layers.first().is_some_and(|layer| layer.cutout)
    }

    pub(crate) fn has_colour_map(&self) -> bool {
        self.has_diffuse() || self.has_specular_map()
    }

    /// Returns whether a layer has a diffuse map.
    pub(crate) fn has_diffuse(&self) -> bool {
        self.layers.iter().any(|layer| layer.diffuse.is_some())
    }

    /// Returns whether a layer has a normal map.
    pub(crate) fn has_normal(&self) -> bool {
        self.layers.iter().any(|layer| layer.normal.is_some())
    }

    /// Returns the first source of the maps `normal` picks, which sizes the image when the
    /// mask does not.
    pub(crate) fn first(&self, normal: bool) -> Option<&Source> {
        self.layers.iter().find_map(|layer| {
            let map = if normal {
                &layer.normal
            } else {
                &layer.diffuse
            };
            map.as_ref().map(|(source, _)| source)
        })
    }

    pub(crate) fn size_sources(
        &self,
        maps: LayerMaps,
    ) -> impl Iterator<Item = (TextureRole, &Source)> {
        let role = match maps {
            LayerMaps::Diffuse => TextureRole::Diffuse,
            LayerMaps::Normal => TextureRole::Normal,
            LayerMaps::Finish => TextureRole::Gloss,
        };
        self.mask
            .iter()
            .chain(self.layers.iter().flat_map(move |layer| {
                let primary = match maps {
                    LayerMaps::Diffuse => &layer.diffuse,
                    _ => &layer.normal,
                };
                primary
                    .iter()
                    .filter(move |(source, _)| {
                        maps != LayerMaps::Finish || (source.gloss && layer.finish.is_some())
                    })
                    .map(|(source, _)| source)
                    .chain(
                        layer
                            .gloss
                            .iter()
                            .filter(move |_| maps == LayerMaps::Finish)
                            .map(|(source, _)| source),
                    )
            }))
            .map(move |source| (role, source))
            .chain(
                self.specular_sources()
                    .filter(move |_| maps != LayerMaps::Normal)
                    .map(|source| (TextureRole::Specular, source)),
            )
    }

    pub(crate) fn sizing(&self, normal: bool) -> Option<&Source> {
        self.mask.as_ref().or_else(|| self.first(normal))
    }

    pub(crate) fn specular_sources(&self) -> impl Iterator<Item = &Source> {
        self.layers
            .iter()
            .filter_map(|layer| layer.specular_map.as_ref().map(|(source, _)| source))
    }

    pub(crate) fn has_specular_map(&self) -> bool {
        self.specular_sources().next().is_some()
    }

    pub(crate) fn has_sampled_finish(&self) -> bool {
        self.layers.iter().any(|layer| layer.finish.is_some())
            && self.layers.iter().any(|layer| {
                layer
                    .normal
                    .as_ref()
                    .is_some_and(|(source, _)| source.gloss)
                    || !layer.gloss.is_empty()
            })
    }

    /// Writes the share each layer has at a texel into `shares`, one per layer in order: the
    /// layers' shares by position, or with a mask value `mask` (red, green and blue as 0 to 1)
    /// the base layers by the mask, red over green over blue over none, and the rest by position.
    /// A base layer the material lacks is skipped, and the last base layer present takes what no
    /// channel of the layers before it claims.
    pub(crate) fn shares(&self, mask: Option<[f32; 3]>, shares: &mut [f32; MAX_BAKED_LAYERS]) {
        shares.fill(0.0);
        let positional = |layer: &LayerPlan| layer.share;
        let Some(mask) = mask else {
            for (share, layer) in shares.iter_mut().zip(&self.layers) {
                *share = positional(layer);
            }
            return;
        };
        let [red, green, blue] = mask.map(|channel| channel.clamp(0.0, 1.0));
        let channels = [red, green, blue, 1.0];
        let last_base = self.layers.iter().rposition(|layer| layer.at < BASE_LAYERS);
        let Some(last_base) = last_base else {
            for (share, layer) in shares.iter_mut().zip(&self.layers) {
                *share = positional(layer);
            }
            return;
        };
        let rest: f32 = self
            .layers
            .iter()
            .filter(|layer| layer.at >= BASE_LAYERS)
            .map(positional)
            .sum();
        let mut remaining = (1.0 - rest).max(0.0);
        for (index, (share, layer)) in shares.iter_mut().zip(&self.layers).enumerate() {
            if layer.at >= BASE_LAYERS {
                *share = positional(layer);
                continue;
            }
            let channel = if index == last_base {
                1.0
            } else {
                channels.get(layer.at).copied().unwrap_or(0.0)
            };
            *share = channel * remaining;
            remaining *= 1.0 - channel;
        }
    }
}

#[cfg(test)]
mod tests;
