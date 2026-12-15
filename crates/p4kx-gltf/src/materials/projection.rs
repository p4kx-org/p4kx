// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use gltf_json::extensions::material::SpecularFactor;
use p4kx_model::{Material, TextureRole, TextureSlot};

use crate::shading::preview;
use crate::texture_roles;

const STRIP_OSCILLATOR_TYPE: f64 = 2.0;
// glTF uses 4% normal-incidence reflectance for a dielectric with the default IOR.
const GLTF_DIELECTRIC_F0: f32 = 0.04;

/// Returns the glTF specular multiplier for a projection or an inactive plastic display.
pub(super) fn specular_factor(material: &Material) -> Option<SpecularFactor> {
    let button = material.shader.eq_ignore_ascii_case("UIMesh");
    let display = material.shader.eq_ignore_ascii_case("DisplayScreen");
    if !(button || display || material.is_transparent_effect())
        || material.flags.no_draw()
        || material.reads_vertex_colours()
        || material.palette.is_some()
        || material.tinted
        || !material.layers.is_empty()
        || material.is_stencil_decal()
        || material.alpha_test != 0.0
    {
        return None;
    }
    if display {
        return inactive_display(material).map(SpecularFactor);
    }
    if !(0.0 < material.opacity && material.opacity < 1.0) {
        return None;
    }
    let artwork = image(material, "TexSlot1", TextureRole::Diffuse)?;
    let non_reflecting = if button {
        pulse(material)
    } else {
        strip(material, artwork)
    };
    non_reflecting.then_some(SpecularFactor(0.0))
}

fn inactive_display(material: &Material) -> Option<f32> {
    if !material.surface_type.eq_ignore_ascii_case("plastic_thin")
        || material.flags.two_sided()
        || material.opacity.to_bits() != 1.0_f32.to_bits()
        || material.textures.len() != 1
        || material.emissive.into_iter().any(|value| value != 0.0)
        || number(&material.public_params, "EmissiveOpacity") != Some(0.0)
    {
        return None;
    }
    let background = material.public_colour("BackColour")?;
    let mask = material.string_gen_mask.trim_matches('%');
    let [reflectance, _, _] = material.specular;
    if material.specular.map(f32::to_bits) != [reflectance.to_bits(); 3] {
        return None;
    }
    if preview::chromatic(material.diffuse) {
        return (reflectance == 0.0
            && matches!(
                mask,
                "EMISSIVE_MAP" | "EMISSIVE_MAP%CRACKS" | "CRACKS%EMISSIVE_MAP"
            )
            && image(material, "TexSlot9", TextureRole::Other).is_some())
        .then_some(0.0);
    }
    let [grey, _, _] = material.diffuse;
    (material.diffuse.map(f32::to_bits) == [grey.to_bits(); 3]
        && background.into_iter().all(|value| grey < value)
        && reflectance > 0.0
        && reflectance <= GLTF_DIELECTRIC_F0
        && matches!(
            mask,
            "NORMAL_MAP%EMISSIVE_REFLECTION" | "EMISSIVE_REFLECTION%NORMAL_MAP"
        )
        && image(material, "TexSlot2", TextureRole::Normal).is_some())
    .then_some(reflectance / GLTF_DIELECTRIC_F0)
}

fn image<'m>(material: &'m Material, name: &str, role: TextureRole) -> Option<&'m TextureSlot> {
    material.textures.iter().find(|slot| {
        slot.map.eq_ignore_ascii_case(name)
            && material.texture_role(&slot.map, &slot.file) == role
            && texture_roles::canonical(&slot.file).is_some()
    })
}

fn number(attributes: &[(String, String)], key: &str) -> Option<f64> {
    let (_, text) = attributes.iter().find(|(name, _)| name == key)?;
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

fn pulse(material: &Material) -> bool {
    let params = &material.public_params;
    material.textures.len() == 2
        && material.string_gen_mask.trim_matches('%') == "PULSEGRADIENT"
        && !material.flags.two_sided()
        && material.emissive.into_iter().all(|value| value == 0.0)
        && number(params, "SpecularIntensity") == Some(0.0)
        && image(material, "TexSlot9", TextureRole::Other).is_some()
        && ["PulseAlpha", "PulseMultiplier", "PulseSpeed"]
            .iter()
            .all(|key| number(params, key).is_some_and(|value| value > 0.0))
}

fn strip(material: &Material, artwork: &TextureSlot) -> bool {
    let Some(motion) = artwork.children.iter().find(|child| child.name == "TexMod") else {
        return false;
    };
    let params = &material.public_params;
    material.textures.len() == 1
        && material.string_gen_mask.trim_matches('%').is_empty()
        && material.specular.into_iter().all(|value| value == 0.0)
        && material.emissive.map(f32::to_bits) == [1.0_f32.to_bits(); 3]
        && material.glow > 0.0
        && number(&motion.attributes, "TexMod_UOscillatorType") == Some(STRIP_OSCILLATOR_TYPE)
        && ["TexMod_UOscillatorRate", "TexMod_UOscillatorAmplitude"]
            .iter()
            .all(|key| number(&motion.attributes, key).is_some_and(|value| value > 0.0))
        && ["DeformStrength", "FrameBlendAmplitude", "FrameBlendSpeed"]
            .iter()
            .all(|key| number(params, key) == Some(0.0))
        && number(params, "StaticAlphaTileScale") == Some(1.0)
        && number(params, "Contrast") == Some(1.0)
}
