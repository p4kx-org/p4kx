// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use effect_cache::select::{Compiled, ShaderSource};
use surface_graph::binding::{LayerValues, MaterialValues};
use surface_graph::binding::{Pass, Table, TableBinding};
use surface_graph::variant::Binding;

use crate::{MaterialDescription, Parameter};

type Fields = BTreeMap<String, Vec<f32>>;

fn attributes(params: &[Parameter]) -> Fields {
    params
        .iter()
        .map(|p| {
            let values = p
                .value
                .split(',')
                .map(|s| s.trim().parse::<f32>().ok().filter(|v| v.is_finite()))
                .collect::<Option<_>>();
            (p.name.clone(), values.unwrap_or_default())
        })
        .collect()
}

fn material(desc: &MaterialDescription) -> Fields {
    let mut fields = attributes(&desc.attributes);
    fields.insert("Diffuse".into(), desc.diffuse.to_vec());
    fields.insert("Specular".into(), desc.specular.to_vec());
    fields.insert("Emittance".into(), desc.emissive.to_vec());
    fields.insert("Shininess".into(), vec![desc.shininess]);
    fields.insert("Opacity".into(), vec![desc.opacity]);
    fields.insert("AlphaTest".into(), vec![desc.alpha_test]);
    let glow = if desc.flags & 0x8000 == 0 {
        0.0
    } else if desc
        .textures
        .iter()
        .any(|t| t.slot == "TexSlot1" && !t.file.is_empty())
    {
        2.0
    } else {
        1.0
    };
    fields.insert("$GlowFactor".into(), vec![glow]);
    fields
}

fn params(desc: &MaterialDescription, source: &ShaderSource, flags: &BTreeSet<String>) -> Fields {
    let mut fields = source.defaults(&desc.shader, flags);
    fields.extend(attributes(&desc.parameters));
    fields
}

fn extend(fields: &mut Fields, prefix: &str, values: Fields) {
    fields.extend(
        values
            .into_iter()
            .map(|(key, value)| (format!("{prefix}.{key}"), value)),
    );
}

fn matrices(desc: &MaterialDescription, values: &mut MaterialValues) {
    for slot in ["TexSlot1", "TexSlot2", "TexSlot6", "TexSlot9"] {
        let texture = desc.textures.iter().find(|t| t.slot == slot);
        let modifier = texture.and_then(|t| t.elements.iter().find(|e| e.name == "TexMod"));
        let fields = modifier.map_or_else(Fields::new, |e| attributes(&e.attributes));
        let number = |key: &str| {
            fields
                .get(key)
                .and_then(|v| v.first())
                .copied()
                .unwrap_or_default()
        };
        let tile = ["TileU", "TileV"].map(|k| match number(k) {
            0.0 => 1.0,
            v => v,
        });
        if texture.is_some() {
            values
                .attributes
                .insert(format!("{slot}.Tiling"), tile.to_vec());
        }
        let key = format!("{slot}.TexCoordMatrix");
        if fields.keys().any(|k| {
            (k.contains("Rotate")
                || k.contains("Oscillator")
                || k.contains("MoveType")
                || k.contains("TexGen"))
                && number(k) != 0.0
        }) {
            values
                .unavailable
                .insert(key, "dynamic or rotated texture coordinates".into());
            continue;
        }
        let mut matrix = [0.0; 16];
        matrix[0] = tile[0];
        matrix[5] = tile[1];
        matrix[10] = 1.0;
        matrix[12] = number("OffsetU");
        matrix[13] = number("OffsetV");
        matrix[15] = 1.0;
        if tile.iter().any(|v| v.to_bits() != 1.0_f32.to_bits())
            || matrix[12] != 0.0
            || matrix[13] != 0.0
        {
            matrix[11] = 1.0;
        }
        values.attributes.insert(key, matrix.to_vec());
    }
}

pub(super) fn resolve(
    desc: &MaterialDescription,
    library: &BTreeMap<&str, &MaterialDescription>,
    source: &ShaderSource,
    flags: &[String],
    has_palette: bool,
    table: &Table,
) -> MaterialValues {
    let mut values = MaterialValues {
        params: params(desc, source, &flags.iter().cloned().collect()),
        attributes: material(desc),
        mtl_flags: u64::from(desc.flags),
        has_palette,
        ..MaterialValues::default()
    };
    if desc.shader.eq_ignore_ascii_case("HumanSkin_V2")
        && let Some(tone) = values.params.remove("BodyColor")
        && tone.len() == 3
    {
        // The compiled skin pass rebases against SourceAverageColor itself.
        values.params.insert("FinalSkinTone".into(), tone);
        values.attributes.insert("Diffuse".into(), vec![1.0; 3]);
    }
    if desc.shader.eq_ignore_ascii_case("Eye")
        && desc
            .textures
            .iter()
            .any(|slot| slot.slot == "TexSlot1" && slot.texture.is_some())
        && let Some(iris) = values.params.get_mut("IrisColor")
    {
        // The shader masks IrisColor with diffuse alpha but multiplies the whole eye by Diffuse.
        for (channel, tint) in iris.iter_mut().zip(desc.diffuse) {
            *channel *= tint;
        }
        values.attributes.insert("Diffuse".into(), vec![1.0; 3]);
    }
    if desc.shader.eq_ignore_ascii_case("Hair") {
        // A standalone surface has no frame depth for the soft intersection fade.
        values.params.insert("SoftIntersection".into(), vec![0.0]);
    }
    matrices(desc, &mut values);
    for layer in super::authored_layers(desc) {
        // A sub-material name without a library still carries its own tint and tiling.
        let mut sources = if layer.material.is_none() && layer.path.is_empty() {
            table
                .default_layer
                .as_ref()
                .map_or_else(Fields::new, |d| d.sources.clone())
        } else {
            Fields::new()
        };
        extend(&mut sources, "layer", attributes(&layer.attributes));
        let sub = layer.material.as_deref().and_then(|id| library.get(id));
        if let Some(sub) = sub {
            extend(&mut sources, "material", material(sub));
            extend(
                &mut sources,
                "param",
                params(sub, source, &sub.gen_mask.iter().cloned().collect()),
            );
        }
        values.layers.insert(
            layer.name.clone(),
            LayerValues {
                sources,
                has_material: sub.is_some(),
            },
        );
    }
    values
}

pub(super) fn bind_mesh(
    values: &mut MaterialValues,
    source: &ShaderSource,
    table: &Table,
    pass: &Pass,
    compiled: &Compiled,
) -> Result<(), String> {
    let binding = TableBinding::new(table, values);
    let inputs = source.pixel_inputs_with(
        &table.family,
        pass.vertex_entry
            .as_deref()
            .or(table.vertex_entry.as_deref()),
        table.domain_entry.as_deref(),
        &table.vertex_instance,
        compiled,
        &|kind, leaf| binding.value(kind, leaf),
        &|leaf| binding.moving(leaf).is_some(),
    )?;
    values.mesh = table.pixel_sources(&inputs);
    Ok(())
}
