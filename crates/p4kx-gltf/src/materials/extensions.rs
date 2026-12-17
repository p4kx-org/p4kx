// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use gltf_json as json;
use json::extensions::material::{
    EmissiveStrength, EmissiveStrengthFactor, Specular, Transmission, TransmissionFactor,
};
use json::material::EmissiveFactor;
use p4kx_model::Material;

use super::projection;
use crate::material_textures::MaterialTextures;

pub(super) fn build(
    material: &Material,
    textures: &MaterialTextures,
) -> (EmissiveFactor, Option<json::extensions::material::Material>) {
    let (emissive_factor, mut extensions) = if textures.emissive.is_none()
        && (material.uses_macro_emission() || material.display_emission_map().is_some())
    {
        (EmissiveFactor([0.0; 3]), None)
    } else {
        emissive(material)
    };
    if let Some(texture) = textures.specular_colour {
        extensions.get_or_insert_default().specular = Some(Specular {
            specular_color_texture: Some(super::texture_info(texture)),
            ..Specular::default()
        });
    } else if let Some(specular_factor) = projection::specular_factor(material) {
        extensions.get_or_insert_default().specular = Some(Specular {
            specular_factor,
            ..Specular::default()
        });
    }
    if material.is_clear_refractive_pane() {
        extensions.get_or_insert_default().transmission = Some(Transmission {
            transmission_factor: TransmissionFactor(1.0),
            ..Transmission::default()
        });
    }
    (emissive_factor, extensions)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "GLB material scalars are f32 and both values are bounded before conversion"
)]
fn emissive(material: &Material) -> (EmissiveFactor, Option<json::extensions::material::Material>) {
    let glow = emission_input(material.glow);
    let scaled = material
        .emissive
        .map(|channel| emission_input(channel) * glow);
    let brightest = scaled.into_iter().fold(1.0, f64::max);
    let factor = EmissiveFactor(scaled.map(|channel| (channel / brightest) as f32));
    let mut extensions: Option<json::extensions::material::Material> = None;
    if brightest > 1.0 {
        let strength = brightest.min(f64::from(f32::MAX)) as f32;
        extensions.get_or_insert_default().emissive_strength = Some(EmissiveStrength {
            emissive_strength: EmissiveStrengthFactor(strength),
        });
    }
    (factor, extensions)
}

fn emission_input(value: f32) -> f64 {
    if value.is_finite() {
        f64::from(value.max(0.0))
    } else {
        0.0
    }
}
