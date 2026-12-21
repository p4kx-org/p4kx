// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_character::{CosmeticKind, Guid, SubMaterial, Texture, cosmetic_parameters, name_hash};
use p4kx_model::Material;

use super::inputs::{ChosenFields, SelectedColour};

const ADVANCED: &str = "CUSTOMISATION_ADVANCED";

// CHF slots are zero-based. The intervening slots belong to the base skin material.
const fn skin_slot(slot: u8) -> Option<&'static str> {
    match slot {
        4 => Some("TexSlot5"),
        8 => Some("TexSlot9"),
        9 => Some("TexSlot10"),
        12 => Some("TexSlot13"),
        13 => Some("TexSlot14"),
        14 => Some("TexSlot15"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cosmetics(BTreeMap<Guid, String>);

impl Cosmetics {
    pub(super) const fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub(super) fn bind(&mut self, texture: &Texture, path: String) -> bool {
        if skin_slot(texture.slot).is_none() || path.is_empty() {
            return false;
        }
        self.0.insert(texture.texture, path);
        true
    }

    pub(super) fn apply(
        &self,
        material: &mut Material,
        sub: &SubMaterial,
        read: &mut ChosenFields,
    ) -> bool {
        let mut bound = false;
        for (index, texture) in sub.textures.iter().enumerate() {
            if let Some(slot) = skin_slot(texture.slot)
                && let Some(file) = self.0.get(&texture.texture)
            {
                material.set_texture(slot, file);
                read.record(format_args!("textures/{index}/texture"));
                read.record(format_args!("textures/{index}/slot"));
                bound = true;
            }
        }
        if !bound {
            return false;
        }
        if !material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == ADVANCED)
        {
            material.string_gen_mask.push('%');
            material.string_gen_mask.push_str(ADVANCED);
        }
        apply_floats(material, sub, read);
        apply_colours(material, sub, read);
        true
    }
}

fn set(material: &mut Material, name: &str, value: String) {
    if let Some((_, current)) = material
        .public_params
        .iter_mut()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
    {
        *current = value;
    } else {
        material.public_params.push((name.to_owned(), value));
    }
}

fn apply_floats(material: &mut Material, sub: &SubMaterial, read: &mut ChosenFields) {
    for (index, param) in sub
        .floats
        .iter()
        .enumerate()
        .filter(|(_, p)| p.value.is_finite())
    {
        let Some((name, kind)) = cosmetic_parameters().get(&param.name) else {
            continue;
        };
        match kind {
            CosmeticKind::Scalar => set(material, name, param.value.to_string()),
            CosmeticKind::LayerOpacity => {
                for channel in ['R', 'G', 'B'] {
                    let key = format!("{name}{channel}");
                    if !sub
                        .floats
                        .iter()
                        .any(|p| p.name == name_hash(&key) && p.value.is_finite())
                    {
                        set(material, &key, param.value.to_string());
                    }
                }
            }
            _ => continue,
        }
        read.record(format_args!("floats/{index}/value"));
    }
}

fn apply_colours(material: &mut Material, sub: &SubMaterial, read: &mut ChosenFields) {
    for (index, param) in sub.colors.iter().enumerate() {
        let Some((name, kind)) = cosmetic_parameters().get(&param.name) else {
            continue;
        };
        let value = match kind {
            CosmeticKind::Colour => {
                let [r, g, b] = read.colour(SelectedColour::new(index, *param));
                format!("{r},{g},{b}")
            }
            CosmeticKind::TileCount | CosmeticKind::Offset => {
                let value = i32::from_le_bytes(param.rgba);
                if *kind == CosmeticKind::TileCount && value <= 0 {
                    continue;
                }
                for channel in 0..4 {
                    read.record(format_args!("colors/{index}/rgba/{channel}"));
                }
                value.to_string()
            }
            _ => continue,
        };
        set(material, name, value);
    }
}
