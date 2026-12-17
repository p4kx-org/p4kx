// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Separates finishing maps from the colour of an opaque panel.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, STENCIL_SLOT, TextureRole};

use super::finishes::image;
use super::{flag, panels};
use crate::shading::preview;
use crate::texture_roles;

/// Checks whether the flat export can preserve one shared metallic hue.
pub(crate) fn flat_reflection(material: &Material) -> bool {
    if preview::primary_lighting(material) != preview::PreviewLighting::Metal {
        return false;
    }
    if flag(material, "STENCIL_MAP") {
        return panels::shared_reflection(material);
    }
    let solid = panels::shared_reflection(material) || single_reflection(material);
    solid && !preview::preview_needs_sample(material)
}

fn single_reflection(material: &Material) -> bool {
    if !material.textures.is_empty() || !flag(material, "USE_DAMAGE_MAP") {
        return false;
    }
    let Some(coat) = super::coat(material) else {
        return false;
    };
    let normal_only =
        preview::black(coat.surface.diffuse) && super::has_slots(coat.surface, &[super::NORMAL]);
    match material.layers.as_slice() {
        [primary] if !flag(material, "WEAR_LAYER") && !flag(material, "SECONDARY_LAYER") => {
            normal_only || panels::painted_tile(primary)
        }
        [_, wear] => normal_only && wear.attribute("PaletteTint") == Some("0"),
        _ => false,
    }
}

/// Returns whether a hard surface requests a separate stencil coordinate set.
pub(crate) fn requests_stencil_uvs(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("HardSurface")
        && flag(material, "STENCIL_MAP")
        && material
            .public_params
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("UseUV2ForStencil"))
            .and_then(|(_, value)| value.trim().parse::<f32>().ok())
            .is_some_and(|value| value.is_finite() && value > 0.0)
        && material.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(STENCIL_SLOT)
                && texture_roles::canonical(&slot.file).is_some()
        })
}

pub(super) fn paired_slots<'a>(
    surface: &'a LayerSurface,
    first: &str,
    second: &str,
) -> Option<&'a str> {
    let mut matched = surface.textures.iter().filter(|slot| {
        slot.map.eq_ignore_ascii_case(first) || slot.map.eq_ignore_ascii_case(second)
    });
    let (Some(a), Some(b), None) = (matched.next(), matched.next(), matched.next()) else {
        return None;
    };
    (!a.map.eq_ignore_ascii_case(&b.map) && a.file.eq_ignore_ascii_case(&b.file))
        .then_some(a.file.as_str())
}

/// A paired reflection tile contributes no diffuse image under resolved paint.
pub(super) fn palette_reflection(material: &Material, surface: &LayerSurface) -> bool {
    let Some((base, wear, weight)) = panels::panel_pair(material) else {
        return false;
    };
    weight == 0.0
        && base.palette_slot() == wear.palette_slot()
        && base.palette_slot().is_some()
        && material.glow == 0.0
        && preview::black(material.emissive)
        && super::exactly_flags(
            material,
            &[
                "VERTCOLORS",
                "USE_DAMAGE_MAP",
                "WEAR_LAYER",
                "PARALLAX_OCCLUSION_MAPPING",
                "MACRO_AO_MAP",
            ],
        )
        && preview::white(surface.diffuse)
        && preview::white(surface.specular)
        && surface.textures.len() == 3
        && surface
            .textures
            .iter()
            .any(|slot| slot.is_layer_reflectance(false))
        && surface.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(super::NORMAL.0)
                && TextureRole::of(&slot.map, &slot.file) == TextureRole::Normal
        })
        && paired_slots(surface, super::REFLECTION.0, "TexSlot8").is_some()
}

pub(super) fn single_tile(material: &Material, primary: &LayerSurface) -> bool {
    if material.reads_vertex_colours() || material.glow != 0.0 || !preview::black(material.emissive)
    {
        return false;
    }
    let plain = super::exactly_flags(material, &["VERTCOLORS", "USE_DAMAGE_MAP"])
        || super::exactly_flags(
            material,
            &["VERTCOLORS", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS"],
        );
    if !plain {
        return shared_diffuse(material, primary);
    }
    panels::panel_diffuse(primary)
        || ((super::has_slots(primary, super::AUXILIARY_PANEL)
            || super::has_slots(
                primary,
                &[
                    super::COLOUR,
                    super::NORMAL,
                    ("TexSlot8", TextureRole::Other),
                ],
            ))
            && super::diffuse_tile(primary).is_some())
}

fn shared_diffuse(material: &Material, surface: &LayerSurface) -> bool {
    const MAPS: &[(&str, TextureRole)] = &[
        super::COLOUR,
        super::NORMAL,
        super::DISPLACEMENT,
        ("TexSlot6", TextureRole::Other),
        ("TexSlot7", TextureRole::Other),
        ("TexSlot8", TextureRole::Blend),
    ];
    super::exactly_flags(
        material,
        &[
            "VERTCOLORS",
            "USE_DAMAGE_MAP",
            "USE_SPECULAR_MAPS",
            "PARALLAX_OCCLUSION_MAPPING",
        ],
    ) && super::has_slots(surface, MAPS)
        && paired_slots(surface, DIFFUSE_SLOT, super::REFLECTION.0).is_some()
        && super::diffuse_path(surface).is_some()
}

fn separate_pattern(material: &Material) -> bool {
    let Some(file) = image(material, STENCIL_SLOT) else {
        return false;
    };
    let role = TextureRole::of(STENCIL_SLOT, file);
    if flag(material, "STENCIL_AS_STICKER") {
        return role == TextureRole::Displacement;
    }
    role == TextureRole::Mask && requests_stencil_uvs(material)
}

pub(super) fn mapped_as(material: &Material, name: &str, role: TextureRole) -> bool {
    image(material, name).is_some_and(|path| TextureRole::of(name, path) == role)
}

pub(super) fn finish_maps(material: &Material) -> bool {
    let stencil = flag(material, "STENCIL_MAP");
    let iridescent = flag(material, "IRIDESCENCE");
    if (stencil && iridescent) || (!stencil && flag(material, "STENCIL_AS_STICKER")) {
        return false;
    }
    if stencil && !separate_pattern(material) {
        return false;
    }
    let macro_map = flag(material, "MACRO_AO_MAP");
    let gradient = iridescent
        && material
            .textures
            .iter()
            .any(|slot| slot.map.eq_ignore_ascii_case("TexSlot10"));
    let normal = flag(material, "MACRO_NORMAL_MAP");
    let height = flag(material, "MACRO_HEIGHT_MAP");
    if (gradient && !mapped_as(material, "TexSlot10", TextureRole::Other))
        || (normal && !mapped_as(material, "TexSlot3", TextureRole::Normal))
        || height != flag(material, "PARALLAX_OCCLUSION_MAPPING")
        || (height && !mapped_as(material, "TexSlot6", TextureRole::Displacement))
    {
        return false;
    }
    let expected = [stencil, gradient, macro_map, normal, height]
        .into_iter()
        .filter(|&active| active)
        .count();
    material.textures.len() == expected
        && (!macro_map
            || image(material, DIFFUSE_SLOT).is_some_and(|file| {
                p4kx_model::is_diffuse_map(DIFFUSE_SLOT, file) && !crate::is_colour_atlas(file)
            }))
}

/// The separate finish has no share in the base tile or its macro shading.
pub(super) fn decorated_panel(material: &Material) -> bool {
    if !(flag(material, "STENCIL_MAP") || flag(material, "IRIDESCENCE"))
        || !flag(material, "WEAR_LAYER")
        || !flag(material, "VERTCOLORS")
        || !flag(material, "USE_DAMAGE_MAP")
        || !material.string_gen_mask.split('%').all(|value| {
            super::panel_flag(value)
                || matches!(
                    value,
                    "STENCIL_MAP"
                        | "STENCIL_AS_STICKER"
                        | "IRIDESCENCE"
                        | "USE_SPECULAR_MAPS"
                        | "MACRO_AO_MAP"
                )
        })
    {
        return false;
    }
    let Some((base, _, weight)) = panels::panel_pair(material) else {
        return false;
    };
    weight == 0.0
        && material.glow == 0.0
        && preview::black(material.emissive)
        && base.palette_slot().is_some()
        && panels::painted_tile(base)
        && base.surface.as_ref().is_some_and(panels::panel_diffuse)
        && finish_maps(material)
}
