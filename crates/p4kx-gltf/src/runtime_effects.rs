// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Material;

const NOISE: &str = "textures/defaults/white_noise.tif";
const GRADIENT: &str = "textures/gradients/black-white.tif";
const PING_INPUTS: [(&str, &str); 4] = [
    ("TexSlot1", NOISE),
    ("TexSlot3", GRADIENT),
    ("TexSlot4", NOISE),
    ("TexSlot11", GRADIENT),
];

/// Identifies an unlit glass monitor whose only image comes from a runtime signal.
pub(crate) fn signal_only_monitor(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("Monitor")
        && material.name.eq_ignore_ascii_case("RTT_Screen")
        && material.surface_type.eq_ignore_ascii_case("glass_dense")
        && plain_opaque(material)
        && !material.flags.two_sided()
        && material.textures.is_empty()
        && material.diffuse.map(f32::to_bits) == [1.0_f32.to_bits(); 3]
        && material.specular.into_iter().all(|v| v == 0.0)
        && material.emissive.into_iter().all(|v| v == 0.0)
        && material.glow == 0.0
        && !material
            .public_params
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("BackColour"))
        && ["ResolutionX", "ResolutionY"]
            .iter()
            .all(|key| positive(material, key).is_some_and(|value| value.fract() == 0.0))
        && ["GrainAmount", "PixelVisibility", "ViewAngle"]
            .iter()
            .all(|key| positive(material, key).is_some())
}

fn plain_opaque(material: &Material) -> bool {
    material.string_gen_mask.is_empty()
        && !material.flags.no_draw()
        && !material.reads_vertex_colours()
        && !material.tinted
        && material.palette.is_none()
        && material.layers.is_empty()
        && material.opacity.to_bits() == 1.0_f32.to_bits()
        && material.alpha_test == 0.0
}

fn positive(material: &Material, key: &str) -> Option<f32> {
    let (_, text) = material
        .public_params
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))?;
    let value: f32 = text.trim().parse().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

fn ping_inputs(material: &Material) -> bool {
    material.textures.len() == PING_INPUTS.len()
        && PING_INPUTS.iter().all(|&(slot, path)| {
            material.textures.iter().any(|binding| {
                binding.map.eq_ignore_ascii_case(slot)
                    && binding
                        .file
                        .bytes()
                        .map(|b| match b {
                            b'\\' => b'/',
                            _ => b.to_ascii_lowercase(),
                        })
                        .eq(path.bytes())
            })
        })
}

/// Identifies paired noise and ramp inputs that drive the Ping animation.
pub(crate) fn uses_animated_noise(material: &Material) -> bool {
    if !material.shader.eq_ignore_ascii_case("Ping")
        || !plain_opaque(material)
        || !ping_inputs(material)
    {
        return false;
    }
    let Some(speed) = positive(material, "NoiseSpeed0") else {
        return false;
    };
    positive(material, "NoiseSpeed1") == Some(speed)
        && [
            "NoiseOctave0",
            "NoiseOctave1",
            "RimWeight",
            "IntersectionWeight",
        ]
        .iter()
        .all(|key| positive(material, key).is_some())
}
