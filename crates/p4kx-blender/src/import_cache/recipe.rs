// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Candidate paint recipes checked against the actual Blender material graph.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::{
    AlphaMode, MaterialDescription, MaterialLayer, Palette, PaletteColours, PaletteEntry,
    Parameter, TextureUse,
};

pub(super) type Colour = [f64; 3];

const WHITE: Colour = [1.0; 3];
const BLACK: Colour = [0.0; 3];

#[derive(Serialize, JsonSchema)]
pub(super) struct Map {
    pub texture: String,
    pub tiling: [f64; 2],
    pub offset: [f64; 2],
}

fn number(params: &[Parameter], name: &str) -> Option<f64> {
    params
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))?
        .value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn map(desc: &MaterialDescription, usage: TextureUse) -> Option<Map> {
    // Illum blend layers reserve TexSlot4 for the primary reflection.
    let primary = usage == TextureUse::Specular
        && desc.shader.eq_ignore_ascii_case("Illum")
        && desc.layers.is_empty()
        && desc.gen_mask.iter().any(|flag| flag == "BLENDLAYER");
    let mut slots = desc.textures.iter().filter(|s| {
        s.usage == usage
            && s.texture.is_some()
            && (!primary || s.slot.eq_ignore_ascii_case("TexSlot4"))
    });
    let slot = slots.next()?;
    if slots.next().is_some() {
        return None;
    }
    let params = slot
        .elements
        .iter()
        .find(|e| e.name == "TexMod")
        .map_or(&[][..], |e| e.attributes.as_slice());
    Some(Map {
        texture: slot.texture.clone()?,
        tiling: ["TileU", "TileV"].map(|name| number(params, name).unwrap_or(1.0)),
        offset: ["OffsetU", "OffsetV"].map(|name| number(params, name).unwrap_or(0.0)),
    })
}

#[derive(Serialize, JsonSchema)]
pub(super) struct Coat {
    pub tint: Colour,
    pub diffuse: Option<Map>,
    pub specular: Colour,
    pub reflection: Option<Map>,
    pub repeat: f64,
    pub macro_map: Option<Map>,
    pub macro_repeat: f64,
    pub detail: Option<Map>,
    pub cutoff: f64,
    pub weight: f64,
    pub detail_strength: f64,
}

impl Coat {
    pub(super) const fn flat(tint: Colour) -> Self {
        Self {
            tint,
            diffuse: None,
            specular: BLACK,
            reflection: None,
            repeat: 1.0,
            macro_map: None,
            macro_repeat: 1.0,
            detail: None,
            cutoff: 0.0,
            weight: 1.0,
            detail_strength: 0.5,
        }
    }

    fn from_material(desc: &MaterialDescription) -> Self {
        Self {
            diffuse: map(desc, TextureUse::Diffuse),
            reflection: map(desc, TextureUse::Specular),
            specular: desc.specular.map(f64::from),
            ..Self::flat(desc.diffuse.map(f64::from))
        }
    }

    fn illum(desc: &MaterialDescription) -> Self {
        let mut coat = Self::from_material(desc);
        let flag = |name: &str| desc.gen_mask.iter().any(|f| f == name);
        if desc.alpha_mode == AlphaMode::Mask {
            if let Some(detail) = map(desc, TextureUse::Detail) {
                coat.detail = Some(detail);
                coat.specular = BLACK;
                coat.reflection = None;
            } else {
                coat.cutoff = f64::from(desc.alpha_test).next_up();
            }
        } else if flag("NORMAL_MAP")
            && !desc.reads_vertex_colours
            && desc.diffuse.iter().all(|v| *v < 0.15)
        {
            if flag("BLENDLAYER") {
                coat.tint = coat.specular;
                if coat.reflection.is_some() {
                    coat.diffuse = coat.reflection.take();
                }
                coat.specular = BLACK;
            } else if !flag("SPECULAR_MAP")
                && desc.surface_type.to_ascii_lowercase().starts_with("metal")
            {
                coat.specular = BLACK;
            }
        }
        coat
    }

    fn shade(&mut self, desc: &MaterialDescription) {
        if desc.gen_mask.iter().any(|flag| flag == "MACRO_AO_MAP") {
            self.macro_map = map(desc, TextureUse::Diffuse);
            self.macro_repeat = number(&desc.parameters, "MacroTiling")
                .filter(|v| *v > 0.0)
                .unwrap_or(1.0)
                .min(4096.0);
        }
    }

    const fn mapped(&self) -> bool {
        self.diffuse.is_some()
            || self.reflection.is_some()
            || self.detail.is_some()
            || self.macro_map.is_some()
    }
}

#[derive(Serialize, JsonSchema)]
pub(super) struct Paint {
    pub base: Coat,
    pub wear: Option<Coat>,
    pub strength: f64,
}

pub(super) struct Materials<'a> {
    pub descriptions: BTreeMap<&'a str, &'a MaterialDescription>,
    pub palettes: BTreeMap<&'a str, &'a Palette>,
}

fn entry(palette: Option<&Palette>, key: Option<PaletteEntry>) -> Option<&PaletteColours> {
    let palette = palette?;
    match key? {
        PaletteEntry::Primary => Some(&palette.primary),
        PaletteEntry::Secondary => Some(&palette.secondary),
        PaletteEntry::Tertiary => Some(&palette.tertiary),
        _ => None,
    }
}

impl<'a> Materials<'a> {
    pub(super) fn new(descriptions: &'a [MaterialDescription], palettes: &'a [Palette]) -> Self {
        Self {
            descriptions: descriptions.iter().map(|m| (m.id.as_str(), m)).collect(),
            palettes: palettes.iter().map(|p| (p.id.as_str(), p)).collect(),
        }
    }

    fn layer(
        &self,
        parent: &MaterialDescription,
        layer: &MaterialLayer,
        palette: Option<&Palette>,
    ) -> Option<Coat> {
        let source = self.descriptions.get(layer.material.as_deref()?)?;
        let mut coat = Coat::from_material(source);
        // The importer reads the shortest round-tripping decimal as a double.
        coat.repeat = layer
            .uv_tiling
            .filter(|v| *v != 0.0)
            .unwrap_or(1.0)
            .to_string()
            .parse()
            .ok()?;
        coat.tint = layer.tint_colour.unwrap_or(source.diffuse).map(f64::from);
        if let Some(colours) = entry(palette, layer.palette) {
            coat.tint = colours.tint.map(f64::from);
            if parent.shader.eq_ignore_ascii_case("HardSurface") && parent.layers.len() == 1 {
                for (value, scale) in coat.tint.iter_mut().zip(source.diffuse) {
                    *value *= f64::from(scale);
                }
            }
            coat.specular = colours.specular.map(f64::from);
            if parent.reads_vertex_colours
                || parent.gen_mask.iter().any(|flag| flag == "MACRO_AO_MAP")
            {
                coat.reflection = None;
            }
        } else if layer.palette.is_none()
            && coat.diffuse.is_none()
            && coat.reflection.is_some()
            && source.diffuse.iter().all(|v| *v == 0.0)
            && parent
                .gen_mask
                .iter()
                .any(|flag| flag == "USE_SPECULAR_MAPS")
        {
            if !parent.reads_vertex_colours && parent.layers.len() == 1 {
                coat.tint = coat.specular;
                coat.diffuse = coat.reflection.take();
                coat.specular = BLACK;
            } else if coat
                .tint
                .iter()
                .chain(&coat.specular)
                .all(|v| v.to_bits() == 1.0_f64.to_bits())
            {
                coat.tint = BLACK;
            }
        }
        if parent.shader.eq_ignore_ascii_case("HardSurface") {
            if !parent.gen_mask.iter().any(|flag| flag == "STENCIL_MAP") {
                coat.detail = map(source, TextureUse::Detail);
            }
            coat.shade(parent);
        }
        Some(coat)
    }

    pub(super) fn paint(
        &self,
        desc: &MaterialDescription,
        palette_id: Option<&str>,
    ) -> Option<Paint> {
        let palette = palette_id
            .or(desc.default_palette.as_deref())
            .and_then(|id| self.palettes.get(id))
            .copied();
        let illum = desc.shader.eq_ignore_ascii_case("Illum");
        let mut base = if illum && desc.layers.is_empty() {
            Coat::illum(desc)
        } else if desc.shader.eq_ignore_ascii_case("HardSurface")
            || desc.shader.eq_ignore_ascii_case("LayerBlend_V2")
        {
            self.layer(desc, desc.layers.first()?, palette)?
        } else {
            return None;
        };
        if !illum && desc.alpha_mode == AlphaMode::Mask {
            base.cutoff = desc.alpha_test.to_string().parse().ok()?;
        }
        let mut paint = Paint {
            base,
            wear: None,
            strength: 0.0,
        };
        if let [primary, layer] = desc.layers.as_slice()
            && layer.name.eq_ignore_ascii_case("Wear")
            && desc.reads_vertex_colours
            && (primary.palette.is_some()
                || paint.base.reflection.is_none()
                || desc.gen_mask.iter().any(|flag| flag == "STENCIL_MAP"))
            && let Some(strength) =
                number(&desc.parameters, "WearBlendBase").filter(|s| *s > 0.0 && *s <= 1.0)
        {
            let mut wear = self.layer(desc, layer, palette)?;
            if wear.tint == BLACK && layer.palette.is_some() && paint.base.macro_map.is_some() {
                wear = Coat::flat(BLACK);
            } else if wear.tint == WHITE && wear.macro_map.is_some() && layer.palette.is_none() {
                wear.specular = BLACK;
                wear.detail = None;
            }
            paint.wear = Some(wear);
            paint.strength = strength;
        }
        (paint.base.mapped() || paint.wear.is_some()).then_some(paint)
    }
}
