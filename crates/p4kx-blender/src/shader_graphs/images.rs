// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use surface_graph::binding::{MaterialValues, Table, TextureSlot};
use surface_graph::reads::{Channel, TextureInput};
use surface_graph::{Encoding, InputClass};

use crate::{AlphaMeaning, MaterialDescription, Texture, TextureEncoding, TextureUse};

const SCREEN: &str = "$RenderToTexture";

pub(super) fn uniform(loader: &dyn p4kx_gltf::TextureLoader, path: &str) -> Option<[f32; 4]> {
    let texture = loader.load(path, 0).ok()?;
    let pixels = texture.image.pixels().as_chunks::<4>().0;
    let first = pixels.first()?;
    pixels
        .iter()
        .all(|pixel| pixel == first)
        .then(|| first.map(|v| f32::from(v) / 255.0))
}

#[derive(Default)]
pub(super) struct Maps {
    pub(super) inputs: BTreeMap<String, TextureInput>,
    pub(super) files: BTreeMap<String, String>,
}

impl Maps {
    fn screen(&mut self, name: String, layer: Option<&str>) {
        self.files.insert(name.clone(), SCREEN.into());
        self.inputs.insert(
            name.clone(),
            TextureInput {
                name,
                class: InputClass::Texture,
                encoding: Encoding::Srgb,
                channels: [
                    Channel::Premultiplied(0),
                    Channel::Premultiplied(1),
                    Channel::Premultiplied(2),
                    Channel::Alpha,
                ],
                unorm: false,
                margin: [0.0; 2],
                volume: None,
                layer: layer.map(str::to_owned),
            },
        );
    }

    fn bind(
        &mut self,
        values: &mut MaterialValues,
        textures: &BTreeMap<&str, &Texture>,
        desc: Option<&MaterialDescription>,
        name: String,
        rule: &TextureSlot,
        layer: Option<&str>,
    ) {
        let slot = desc.and_then(|m| {
            m.textures
                .iter()
                .find(|t| t.slot.eq_ignore_ascii_case(&rule.slot))
        });
        if slot.is_some_and(|s| s.file.eq_ignore_ascii_case(SCREEN)) {
            self.screen(name, layer);
            return;
        }
        let texture = slot
            .and_then(|s| s.texture.as_deref())
            .and_then(|id| textures.get(id));
        if slot.is_some_and(|s| !s.file.is_empty()) && texture.is_none() {
            return;
        }
        let Some(texture) =
            texture.filter(|t| !rule.attached || t.alpha == AlphaMeaning::Smoothness)
        else {
            if let Some(absent) = &rule.absent {
                values.constant_textures.insert(name, absent.channels);
            }
            return;
        };
        let normal = slot.is_some_and(|t| t.usage == TextureUse::Normal);
        let encoding = if rule.attached {
            Encoding::Linear
        } else if normal {
            Encoding::Signed
        } else if texture.encoding == Some(TextureEncoding::Srgb) {
            Encoding::Srgb
        } else {
            Encoding::Linear
        };
        let channels = channels(rule.attached);
        values
            .texture_sizes
            .insert(name.clone(), (texture.width, texture.height));
        self.files.insert(name.clone(), texture.id.clone());
        self.inputs.insert(
            name.clone(),
            TextureInput {
                name,
                class: InputClass::Texture,
                encoding,
                channels,
                unorm: !normal,
                margin: [0.0; 2],
                volume: None,
                layer: layer.map(str::to_owned),
            },
        );
    }
}

pub(super) fn resolve(
    desc: &MaterialDescription,
    material: &BTreeMap<&str, &MaterialDescription>,
    textures: &BTreeMap<&str, &Texture>,
    table: &Table,
    values: &mut MaterialValues,
) -> Maps {
    let mut maps = Maps::default();
    engine(&mut maps, textures, table);
    for (name, rule) in &table.material_textures {
        maps.bind(values, textures, Some(desc), name.clone(), rule, None);
    }
    for layer in super::authored_layers(desc) {
        let sub = layer
            .material
            .as_deref()
            .and_then(|id| material.get(id))
            .copied();
        for (suffix, rule) in &table.layer_textures {
            maps.bind(
                values,
                textures,
                sub,
                format!("{}_{suffix}", layer.name),
                rule,
                Some(&layer.name),
            );
        }
    }
    for (name, rule) in &table.missing_layers {
        if table.default_layer.is_some()
            && rule.copy.is_empty()
            && !values.layers.contains_key(name)
        {
            for (suffix, slot) in &table.layer_textures {
                maps.bind(
                    values,
                    textures,
                    None,
                    format!("{name}_{suffix}"),
                    slot,
                    Some(name),
                );
            }
        }
    }
    maps
}
fn engine(maps: &mut Maps, textures: &BTreeMap<&str, &Texture>, table: &Table) {
    for (name, path) in &table.engine_textures {
        if let Some(t) = textures
            .values()
            .find(|t| t.source.eq_ignore_ascii_case(path))
        {
            maps.files.insert(name.clone(), t.id.clone());
            maps.inputs.insert(
                name.clone(),
                TextureInput {
                    name: name.clone(),
                    class: InputClass::EngineTexture,
                    encoding: Encoding::Linear,
                    channels: [
                        Channel::Color(0),
                        Channel::Color(1),
                        Channel::Color(2),
                        Channel::Alpha,
                    ],
                    unorm: true,
                    margin: [half_texel(t.width), half_texel(t.height)],
                    volume: (path == super::volume::HUE_TABLE).then_some([
                        t.height,
                        t.height,
                        t.width / t.height,
                    ]),
                    layer: None,
                },
            );
        }
    }
}
fn half_texel(width: u32) -> f32 {
    u16::try_from(width).map_or(0.0, |v| 0.5 / f32::from(v))
}
const fn channels(attached: bool) -> [Channel; 4] {
    if attached {
        [
            Channel::Alpha,
            Channel::Constant(0.0),
            Channel::Constant(0.0),
            Channel::Constant(0.0),
        ]
    } else {
        [
            Channel::Color(0),
            Channel::Color(1),
            Channel::Color(2),
            Channel::Alpha,
        ]
    }
}
