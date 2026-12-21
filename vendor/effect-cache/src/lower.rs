// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Diogo Trindade

use crate::{
    MeshBinding, Translated,
    select::{Compiled, ShaderSource},
};
use std::collections::{BTreeMap, BTreeSet};
use surface_graph::bind::{Sources, bindings};
use surface_graph::reads::{TextureInput, plain_reads};
use surface_graph::tidy::surface::{Targets, blended, lighting_models, standard, unlit};
use surface_graph::tidy::{Meta, TRANSLATOR_VERSION, check::check, hair, lit, tidy};
use surface_graph::{
    LightingType, ShaderGraph, Source,
    binding::{Blend, Table},
    graph::Op,
    variant::{LiveClass, LiveValue, Variant},
};

const CHECK_TRIALS: u64 = 40;
const CHECK_TOLERANCE: f32 = 1e-3;
/// The value of each `parameter` and `packed_field` input: a number, or
/// three numbers for a vector input. A component that the graph does not
/// read is 0. A palette entry has no value here.
pub fn input_values(live: &BTreeMap<String, LiveValue>) -> serde_json::Value {
    let mut floats: BTreeMap<&str, f32> = BTreeMap::new();
    let mut vectors: BTreeMap<&str, [f32; 3]> = BTreeMap::new();
    for l in live.values() {
        let (LiveClass::Parameter | LiveClass::PackedField, Some(value)) = (l.live.class, l.value)
        else {
            continue;
        };
        match l.live.component {
            Some(c) => vectors.entry(l.live.name.as_str()).or_default()[c as usize % 3] = value,
            None => {
                floats.insert(l.live.name.as_str(), value);
            }
        }
    }
    let mut out = serde_json::Map::new();
    out.extend(
        floats
            .into_iter()
            .map(|(name, v)| (name.to_owned(), serde_json::json!(v))),
    );
    out.extend(
        vectors
            .into_iter()
            .map(|(name, v)| (name.to_owned(), serde_json::json!(v))),
    );
    serde_json::Value::Object(out)
}
fn mixed_lighting_type(types: &[LightingType]) -> Option<LightingType> {
    use LightingType::{ClearCoat, Cloth, Standard};
    let rank = |t: &LightingType| [Standard, ClearCoat, Cloth].iter().position(|x| x == t);
    match types {
        [] => None,
        [first, rest @ ..] if rest.iter().all(|t| t == first) => Some(*first),
        _ if types.iter().all(|t| rank(t).is_some()) => {
            types.iter().max_by_key(|t| rank(t)).copied()
        }
        _ => None,
    }
}

pub struct Lower<'a> {
    pub source: &'a ShaderSource,
    pub compiled: &'a Compiled,
    pub table: &'a Table,
    pub flags: &'a [String],
    pub blend: Option<Blend>,
    pub mesh: &'a MeshBinding,
    pub translated: &'a Translated,
}

impl Lower<'_> {
    pub fn checked(
        self,
        mut variant: Variant,
        mut textures: BTreeMap<String, TextureInput>,
    ) -> Result<ShaderGraph, String> {
        let Self {
            source,
            compiled,
            table,
            flags,
            blend,
            mesh,
            translated,
        } = self;
        let (cut, lobes) = (translated.lit.clone(), translated.hair.clone());
        let (lighting_type, surface, _forms) = match (blend, cut, lobes, &table.lit) {
            // The opt-in two-lobe hair prototype: the opacity root is the
            // alpha of the blend (target-one alpha for SRC1_ALPHA).
            (Some(blend), _, Some(cut), Some(_)) => {
                let surface = hair::surface(&mut variant.graph, &cut, blend, &variant.roots)?;
                (LightingType::HairLobes, surface, None)
            }
            (Some(blend), Some(cut), _, Some(rule)) => {
                let surface = lit::glass(
                    &mut variant.graph,
                    &cut,
                    blend,
                    &variant.roots,
                    &rule.roles.behind,
                )?;
                (LightingType::Glass, surface, None)
            }
            (Some(blend), _, _, _) => {
                let surface =
                    unlit(&mut variant.graph, blend, &variant.roots).map_err(|e| e.to_string())?;
                (LightingType::Unlit, surface, None)
            }
            (None, _, _, _) => {
                let targets = Targets::from_roots(&variant.roots).map_err(|e| e.to_string())?;
                // A decal that the game blends onto the surface below writes no
                // lighting model: it is lit as the surface of lighting model 0.
                // The blend comes from a runtime flag of the object, or from a
                // generation flag of the material (`decal_flag`).
                let decal_blend = table
                    .alpha_blend_flag
                    .as_deref()
                    .is_some_and(|flag| source.has_runtime_flag(compiled, flag))
                    || table
                        .decal_flag
                        .as_ref()
                        .is_some_and(|flag| flags.contains(flag));
                let lighting_type = if decal_blend {
                    *table
                        .lighting_models
                        .get("0")
                        .ok_or("lighting model 0 has no lighting type")?
                } else {
                    // The shader can select the lighting model for each pixel. All the
                    // models that it can write must have one lighting type.
                    let models = lighting_models(&variant.graph, targets.normal[3])
                        .ok_or("the lighting model is not a constant")?;
                    let mut types = Vec::new();
                    for model in &models {
                        let lighting = table.lighting_models.get(&model.to_string());
                        types.push(*lighting.ok_or_else(|| {
                            format!("lighting model {model} has no lighting type")
                        })?);
                    }
                    mixed_lighting_type(&types).ok_or_else(|| {
                        format!("the lighting models {models:?} have more than one lighting type")
                    })?
                };
                // The surface values before the G-buffer encode, where that is proven.
                let (surface, forms) = if decal_blend {
                    blended(&mut variant.graph, &targets)?
                } else {
                    standard(&mut variant.graph, &targets).map_err(|e| e.to_string())?
                };
                (lighting_type, surface, Some(forms))
            }
        };

        // The textures that the graph reads. A dither texture has no file:
        // its read becomes the `view` input `view_dither` (`plain_reads`).
        let mut read: BTreeSet<String> = BTreeSet::new();
        for n in variant.graph.live(&surface.roots()) {
            if let Op::Tex(tex) = &variant.graph.node(n).op {
                if !table.dither_textures.contains_key(&tex.image) {
                    read.insert(tex.image.clone());
                }
            }
        }
        textures.retain(|image, _| read.contains(image));
        if let Some(image) = read.iter().find(|image| !textures.contains_key(*image)) {
            return Err(format!("unresolved image {image}"));
        }
        let dither: Vec<String> = table.dither_textures.keys().cloned().collect();
        let (graph, roots) = plain_reads(
            &variant.graph,
            &surface.roots(),
            &textures,
            &table.clamp_samplers,
            &dither,
        )
        .map_err(|e| e.to_string())?;
        let surface = surface.with_roots(&roots).map_err(|e| e.to_string())?;
        let sources = Sources {
            live: &variant.live,
            mesh,
            view_prefixes: &table.view_prefixes,
            textures: &textures,
        };
        let inputs = bindings(&graph, &roots, &sources).map_err(|e| e.to_string())?;
        let spirv_hash = compiled.hash.as_str();
        let context = format!(
            "{spirv_hash} {TRANSLATOR_VERSION} {lighting_type:?} {blend:?} {mesh:?} {:?} {table:?}",
            textures
        );
        let variant_key = variant.key(&context);
        let meta = Meta {
            source: Source {
                spirv_hash: spirv_hash.to_owned(),
                translator_version: TRANSLATOR_VERSION.to_owned(),
            },
            family: table.family.clone(),
            variant_key: variant_key.clone(),
            lighting_type,
        };
        let tidy_graph = tidy(&graph, &surface, &inputs, &meta).map_err(|e| e.to_string())?;
        let proof = check(
            &graph,
            &surface,
            &inputs,
            &tidy_graph,
            CHECK_TRIALS,
            CHECK_TOLERANCE,
        )
        .map_err(|e| e.to_string())?;
        if !proof.equal() {
            return Err(format!(
                "shader equivalence check failed ({:?})",
                proof.mismatches.first()
            ));
        }
        Ok(tidy_graph)
    }
}
