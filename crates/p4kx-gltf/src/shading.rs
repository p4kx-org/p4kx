// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{LayerSurface, Material, MaterialLayer};

use crate::surface_finish::SurfaceFinish;
use crate::texture_pixels::metal_share;

pub(crate) mod preview;

const METAL_SPECULAR: f32 = 0.5;
const DARK_DIFFUSE: f32 = 0.2;
const TEXTURE_GLOSS_ROUGHNESS: f32 = 0.5;
const MAX_SHININESS: f32 = 255.0;

const TEXTURE_GLOSS_SHADERS: [&str; 3] = ["HardSurface", "LayerBlend_V2", "Layer"];

/// The base colours, metal classification and roughness of a material without textures.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Shading {
    /// The base colour, linear, clamped to 0 to 1: the specular colour of a metal, else the
    /// diffuse colour; for a layered material the weighted blend of the layers' colours, each
    /// moving from its tinted diffuse towards its specular colour by its metal share.
    pub colour: [f32; 3],
    /// Whether the surface is a metal.
    pub metal: bool,
    /// The roughness from 0 to 1.
    pub roughness: f32,
    /// The diffuse colour, linear, as the material gives it or its layers blend it.
    pub diffuse: [f32; 3],
    /// The specular colour, linear, as the material gives it or its layers blend it.
    pub specular: [f32; 3],
}

/// Returns how `material` is shaded.
///
/// A material with `MatLayers` whose layer files were read (see
/// [`MaterialStatus::load`](p4kx_model::MaterialStatus::load)) is shaded by its layers: each
/// layer has its own file's diffuse colour times the layer's tint, or the palette entry of its
/// `PaletteTint` with that entry's specular colour and glossiness, all clamped to 0 to 1 first.
/// The layers are weighted by position: the first with `1 - WearBlendBase`, the others with
/// `WearBlendBase` between them. A layer whose file is missing has no weight; when nothing
/// resolved has weight, the material is shaded by its own colours, as is any material without
/// layers.
#[must_use]
pub fn shading(material: &Material) -> Shading {
    shaded_layers(material).map_or_else(|| plain(material), mix_layers)
}

impl Shading {
    /// Returns the flat colour when mapped layers use neutral image multipliers.
    pub(crate) fn flat_colour(&self, material: &Material) -> [f32; 3] {
        if !self.metal
            && preview::white(self.colour)
            && crate::airlock_trim::has_flat_panel_colour(material)
        {
            return unit(material.diffuse);
        }
        let [layer] = material.layers.as_slice() else {
            return self.colour;
        };
        if !self.metal
            || !preview::white(self.specular)
            || preview::black(self.diffuse)
            || layer.palette_entry.is_some()
            || !layer
                .surface
                .as_ref()
                .is_some_and(|s| luminance(s.diffuse) < DARK_DIFFUSE)
        {
            return self.colour;
        }
        let source = crate::texture_roles::sources_of(&material.textures, false).diffuse;
        let mapped =
            crate::layer_plan::export_layers(material, source.as_ref()).is_some_and(|plan| {
                plan.mask.is_none()
                    && plan
                        .layers
                        .first()
                        .is_some_and(|tile| tile.diffuse.is_some() && tile.specular_map.is_some())
            });
        // Unit reflectance scales the map. Only the tinted diffuse carries a flat colour.
        if mapped { self.diffuse } else { self.colour }
    }
}

fn plain(material: &Material) -> Shading {
    let metal = is_metal(material);
    let colour = if metal {
        material.specular
    } else {
        stencil_colour(material)
            .or_else(|| display_colour(material))
            .unwrap_or(material.diffuse)
    };
    Shading {
        colour: colour.map(|channel| channel.clamp(0.0, 1.0)),
        metal,
        roughness: plain_roughness(material),
        diffuse: material.diffuse,
        specular: material.specular,
    }
}

fn display_colour(material: &Material) -> Option<[f32; 3]> {
    if !material.layers.is_empty() || material.tinted {
        return None;
    }
    if crate::runtime_effects::signal_only_monitor(material) {
        // With the runtime signal off, the screen's white multiplier receives black.
        return Some([0.0; 3]);
    }
    let background = material.display_background()?;
    if preview::white(material.diffuse) {
        return Some(background);
    }
    let [red, green, blue] = material.diffuse.map(f32::to_bits);
    let neutral = red == green && green == blue;
    let darkest = material.diffuse.into_iter().fold(f32::INFINITY, f32::min);
    if material.palette.is_some()
        || !(neutral || inactive_glass_display(material))
        || background.iter().any(|&value| value >= darkest)
    {
        return None;
    }
    let runtime = material.textures.iter().any(|slot| {
        slot.map.eq_ignore_ascii_case("TexSlot9")
            && slot.file.trim().eq_ignore_ascii_case("$RenderToTexture")
    });
    runtime.then_some(background)
}

fn inactive_glass_display(material: &Material) -> bool {
    material.surface_type.eq_ignore_ascii_case("glass_thin")
        && material.opacity >= 1.0
        && material.alpha_test == 0.0
        && preview::black(material.emissive)
        && material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "EMISSIVE_MAP")
        && material
            .public_params
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("EmissiveOpacity"))
            .is_some_and(|(_, value)| value.trim().parse::<f32>() == Ok(0.0))
}

/// Returns the colour of the motif of a stencil decal drawn by its stencil map that takes its own
/// colour: its `StencilDiffuseColor`; a palette tint (which sets the diffuse colour) wins.
fn stencil_colour(material: &Material) -> Option<[f32; 3]> {
    material
        .stencil_motif()
        .and_then(|stencil| stencil.colour)
        .filter(|_| !material.tinted)
}

/// Returns the roughness of `material` from its shininess, or half where gloss comes from
/// textures and layers; a palette gives the glossiness of its paint.
fn plain_roughness(material: &Material) -> f32 {
    let texture_gloss = TEXTURE_GLOSS_SHADERS
        .iter()
        .any(|name| material.shader.eq_ignore_ascii_case(name));
    if texture_gloss && !material.tinted {
        TEXTURE_GLOSS_ROUGHNESS
    } else {
        1.0 - (material.shininess / MAX_SHININESS).clamp(0.0, 1.0)
    }
}

fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    0.0722_f32.mul_add(blue, 0.2126_f32.mul_add(red, 0.7152 * green))
}

/// Metals have a bright specular colour, and either a metal surface type or a dark diffuse colour.
///
/// A palette whose entry has a bright specular colour, such as the bare metal of the Prospector,
/// paints a metal; the usual paints have a specular colour far below the threshold.
pub(crate) fn is_metal(material: &Material) -> bool {
    luminance(material.specular) >= METAL_SPECULAR
        && (is_named_metal(material) || luminance(material.diffuse) < DARK_DIFFUSE)
}

pub(crate) fn is_dark_metal(material: &Material) -> bool {
    luminance(unit(material.diffuse)) < DARK_DIFFUSE && is_metal(material)
}

fn is_named_metal(material: &Material) -> bool {
    material
        .surface_type
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("metal"))
}

/// Returns whether the plain surface colour uses the material's own diffuse colour.
pub(crate) fn uses_plain_diffuse(material: &Material) -> bool {
    if luminance(material.specular) >= METAL_SPECULAR {
        !is_named_metal(material)
    } else {
        stencil_colour(material).is_none()
    }
}

/// What one layer gives without its textures, all colours linear and clamped to 0 to 1.
pub(crate) struct Layer {
    /// The layer's own diffuse colour times its tint; a diffuse texture multiplies it.
    pub(crate) diffuse: [f32; 3],
    pub(crate) specular: [f32; 3],
    colour: [f32; 3],
    /// How metallic the layer is, 0 to 1.
    pub(crate) metal: f32,
    pub(crate) roughness: f32,
    pub(crate) finish: Option<SurfaceFinish>,
}

/// A layer whose file was read, with its position and its share of the material.
pub(crate) struct Shaded {
    pub(crate) at: usize,
    /// The share by position, see [`shading`]; 0 for a layer the wear share does not reach.
    pub(crate) share: f32,
    pub(crate) layer: Layer,
}

fn unit(colour: [f32; 3]) -> [f32; 3] {
    colour.map(|channel| channel.clamp(0.0, 1.0))
}

fn shade(layer: &MaterialLayer, surface: &LayerSurface, sampled_finish: bool) -> Layer {
    let finish = sampled_finish.then(|| SurfaceFinish::layer(layer));
    let (tint, specular, smoothness) = layer.palette_entry.map_or_else(
        || {
            (
                layer.tint(),
                surface.specular,
                1.0 - TEXTURE_GLOSS_ROUGHNESS,
            )
        },
        |entry| (entry.tint, entry.specular, entry.glossiness / MAX_SHININESS),
    );
    let [red, green, blue] = unit(surface.diffuse);
    let [tint_red, tint_green, tint_blue] = unit(tint);
    let diffuse = [red * tint_red, green * tint_green, blue * tint_blue];
    let specular = unit(specular);
    let metal = metal_share(specular);
    let [diffuse_red, diffuse_green, diffuse_blue] = diffuse;
    let [specular_red, specular_green, specular_blue] = specular;
    let towards = |from: f32, to: f32| (to - from).mul_add(metal, from);
    Layer {
        diffuse,
        specular,
        colour: [
            towards(diffuse_red, specular_red),
            towards(diffuse_green, specular_green),
            towards(diffuse_blue, specular_blue),
        ],
        metal,
        roughness: finish.map_or_else(
            || {
                smoothness
                    .clamp(0.0, 1.0)
                    .mul_add(-layer.gloss_mult().clamp(0.0, 1.0), 1.0)
            },
            SurfaceFinish::fallback_roughness,
        ),
        finish,
    }
}
fn mix(into: &mut [f32; 3], from: [f32; 3], share: f32) {
    for (target, value) in into.iter_mut().zip(from) {
        *target = value.mul_add(share, *target);
    }
}

/// Returns the layers of `material` whose files were read, each with its share by position, or
/// `None` when the material is shaded by its own colours.
pub(crate) fn shaded_layers(material: &Material) -> Option<Vec<Shaded>> {
    let layers = &material.layers;
    let hard_surface = material.shader.eq_ignore_ascii_case("HardSurface");
    let sampled_finish = hard_surface && layers.iter().any(|layer| layer.palette_entry.is_some());
    let shares =
        material.layer_shares(|at| layers.get(at).is_some_and(|layer| layer.surface.is_some()))?;
    Some(
        layers
            .iter()
            .zip(shares)
            .enumerate()
            .filter_map(|(at, (layer, share))| {
                let mut shaded = shade(layer, layer.surface.as_ref()?, sampled_finish);
                if hard_surface && preview::uses_diffuse_fallback(layer, &shaded) {
                    shaded.metal = 0.0;
                    shaded.colour = shaded.diffuse;
                }
                Some(Shaded {
                    at,
                    share,
                    layer: shaded,
                })
            })
            .collect(),
    )
}

fn mix_layers(shaded: Vec<Shaded>) -> Shading {
    let mut mixed = Shading {
        colour: [0.0; 3],
        metal: false,
        roughness: 0.0,
        diffuse: [0.0; 3],
        specular: [0.0; 3],
    };
    let mut metal_total = 0.0_f32;
    for Shaded { share, layer, .. } in shaded {
        if share <= 0.0 {
            continue;
        }
        mix(&mut mixed.colour, layer.colour, share);
        mix(&mut mixed.diffuse, layer.diffuse, share);
        mix(&mut mixed.specular, layer.specular, share);
        mixed.roughness = layer.roughness.mul_add(share, mixed.roughness);
        metal_total = layer.metal.mul_add(share, metal_total);
    }
    mixed.colour = mixed.colour.map(|channel| channel.clamp(0.0, 1.0));
    mixed.metal = metal_total >= 0.5;
    mixed
}

#[cfg(test)]
mod tests {
    use p4kx_model::{Material, MaterialLibrary, TintEntry, TintPalette};

    use super::shading;

    type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    const MAP: &str = r#"<Texture Map="TexSlot7" File="a/b_stencil.tif"/>"#;
    const PARAMS: &str = r#"StencilDiffuseColor="0.1,0.2,0.3" StencilTintOverride="1""#;

    fn decal(textures: &str) -> Result<Material> {
        let xml = format!(
            r#"<Material><SubMaterials><Material Name="d" Shader="MeshDecal" StringGenMask="%STENCIL_MAP" Diffuse="1,1,1">
            <Textures>{textures}</Textures><PublicParams {PARAMS}/></Material></SubMaterials></Material>"#
        );
        let library = MaterialLibrary::parse("a", xml.as_bytes())?;
        Ok(library.materials.into_iter().next().ok_or("a material")?)
    }

    #[test]
    fn a_stencil_decal_is_drawn_in_its_stencil_colour_and_a_palette_tint_wins() -> Result {
        let material = decal(MAP)?;
        assert_eq!(shading(&material).colour, [0.1, 0.2, 0.3]);

        let entry = TintEntry {
            tint: [0.5, 0.6, 0.7],
            ..TintEntry::default()
        };
        let palette = TintPalette::new("p", [entry; 3], [1.0; 3]);
        let tinted = palette
            .apply(&material)
            .ok_or("the decal takes the palette")?;
        assert_eq!(shading(&tinted).colour, [0.5, 0.6, 0.7]);
        Ok(())
    }

    #[test]
    fn a_decal_drawn_by_its_diffuse_map_keeps_its_own_colour() -> Result {
        let by_diffuse = decal(r#"<Texture Map="TexSlot1" File="a/b_diff.tif"/>"#)?;
        assert_eq!(shading(&by_diffuse).colour, [1.0; 3]);
        Ok(())
    }
}
