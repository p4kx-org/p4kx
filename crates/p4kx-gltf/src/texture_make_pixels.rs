// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_texture::{DdsTransfer, RgbaImage};

use crate::surface_finish::SurfaceFinish;
use crate::texture_loader::LoadedTexture;

use super::{Made, Outcome, encode, load};
use crate::texture_cache::Decoded;
use crate::texture_origins::{TextureComponents, TexturePaletteUse};
use crate::texture_pixels::{
    Coverage, MetallicRoughness, Smoothness, base_colour, metallic_roughness, normal_map,
    opacity_colour,
};
use crate::texture_plan::{BaseAlpha, BaseColour, Failure, Job, Key};
use crate::texture_report::TextureRole;

fn encode_base(
    mut image: RgbaImage,
    alpha: BaseAlpha,
    outcome: &mut Outcome,
) -> Result<super::EncodedImage, String> {
    if let BaseAlpha::Clip { cutoff_bits } = alpha {
        // BLEND has no alpha test. Clip before applying the material opacity.
        image.clip_alpha(f32::from_bits(cutoff_bits));
    }
    if alpha != BaseAlpha::Opaque {
        outcome.minimum_alpha = image
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[3])
            .min();
    }
    encode(&image, DdsTransfer::Srgb)
}

pub(super) fn make_flat_macro(
    job: &Job,
    scale: f32,
    decoded: &Decoded,
    outcome: &mut Outcome,
    failures: &mut Vec<Failure>,
) -> Made {
    let (role, source) = job.primary()?;
    let diffuse = load(decoded, role, Some(source), failures)?;
    outcome
        .texture_sources
        .push(diffuse.colour_contribution(TextureComponents::Color));
    Some(
        crate::layer_bake::flat_macro(&diffuse, scale)
            .map_err(|error| error.to_string())
            .and_then(|image| encode_base(image, BaseAlpha::Opaque, outcome)),
    )
}

const fn base_source(role: TextureRole, combined: bool) -> BaseColour {
    match (role, combined) {
        (TextureRole::Specular, _) => BaseColour::Reflection,
        (_, true) => BaseColour::Baked,
        (_, false) => BaseColour::Material,
    }
}

fn mask_channel(scalp: bool, diffuse: &LoadedTexture) -> (Coverage, TextureComponents) {
    if !scalp || !diffuse.uses_opacity() {
        return (Coverage::Red, TextureComponents::Color);
    }
    let has_mask = diffuse
        .image
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] < u8::MAX);
    if has_mask {
        (Coverage::Alpha, TextureComponents::Alpha)
    } else {
        (Coverage::Red, TextureComponents::ColorAndAlpha)
    }
}

fn make_opacity(
    job: &Job,
    alpha: BaseAlpha,
    diffuse: &LoadedTexture,
    outcome: &mut Outcome,
) -> Result<super::EncodedImage, String> {
    let (coverage, components) = if let Some(colours) = job.tints.decal {
        outcome.palette_use = TexturePaletteUse::Decal;
        (Coverage::Stencil(colours), TextureComponents::Color)
    } else {
        mask_channel(alpha == BaseAlpha::Scalp, diffuse)
    };
    outcome
        .texture_sources
        .push(diffuse.contribution(components));
    let image = opacity_colour(&diffuse.image, coverage).map_err(|error| error.to_string())?;
    encode_base(image, alpha, outcome)
}

pub(super) fn make_base(
    job: &Job,
    alpha: BaseAlpha,
    decoded: &Decoded,
    outcome: &mut Outcome,
    failures: &mut Vec<Failure>,
) -> Made {
    let (role, source) = job.primary()?;
    let diffuse = load(decoded, role, Some(source), failures)?;
    let other = job
        .specular
        .as_ref()
        .filter(|_| role != TextureRole::Specular);
    let specular = load(decoded, TextureRole::Specular, other, failures);
    outcome.colour = base_source(role, specular.is_some() || alpha == BaseAlpha::Iris);
    if source.opacity {
        return Some(make_opacity(job, alpha, &diffuse, outcome));
    }
    if specular.is_some() {
        outcome.palette_use = TexturePaletteUse::DiffuseAndSpecular;
    }
    let mask = if let Some(source) = job.decal_mask() {
        let mask = load(decoded, TextureRole::Diffuse, Some(source), failures)?;
        outcome
            .texture_sources
            .push(mask.contribution(TextureComponents::Color));
        Some(mask)
    } else {
        None
    };
    let reads_alpha = match alpha {
        BaseAlpha::Iris => diffuse.has_alpha,
        BaseAlpha::Opaque => false,
        _ => diffuse.uses_opacity(),
    };
    let components = if mask.is_none() && reads_alpha {
        TextureComponents::ColorAndAlpha
    } else {
        TextureComponents::Color
    };
    outcome
        .texture_sources
        .push(diffuse.colour_contribution(components));
    outcome.texture_sources.extend(
        specular
            .iter()
            .map(|texture| texture.colour_contribution(TextureComponents::Color)),
    );
    Some(
        base_colour(
            &diffuse,
            specular.as_deref(),
            job.tints,
            alpha,
            mask.as_deref().map(|texture| &texture.image),
        )
        .map_err(|error| error.to_string())
        .and_then(|image| encode_base(image, alpha, outcome)),
    )
}

pub(super) fn make_normal(
    job: &Job,
    decoded: &Decoded,
    outcome: &mut Outcome,
    failures: &mut Vec<Failure>,
) -> Made {
    let normal = load(decoded, TextureRole::Normal, job.normal.as_ref(), failures)?;
    outcome
        .texture_sources
        .push(normal.contribution(TextureComponents::Color));
    Some(
        normal_map(&normal.image)
            .map_err(|error| error.to_string())
            .and_then(|image| encode(&image, DdsTransfer::Linear)),
    )
}

pub(super) fn make_packed(
    job: &Job,
    decoded: &Decoded,
    outcome: &mut Outcome,
    failures: &mut Vec<Failure>,
) -> Made {
    let normal = load(decoded, TextureRole::Normal, job.normal.as_ref(), failures)
        .filter(|normal| normal.has_alpha);
    let explicit = if normal.is_none() {
        job.explicit_gloss
            .iter()
            .find_map(|source| load(decoded, TextureRole::Gloss, Some(source), failures))
    } else {
        None
    };
    let specular = load(
        decoded,
        TextureRole::Specular,
        job.specular.as_ref(),
        failures,
    );
    let finish = match job.key {
        Key::MetallicRoughness { finish, .. } => finish,
        _ => None,
    };
    let inputs = PackedInputs {
        normal: normal.as_deref(),
        gloss: explicit.as_deref(),
        specular: specular.as_deref(),
    };
    match metallic_roughness(
        inputs.smoothness(finish),
        inputs.specular,
        job.tints.specular,
        finish,
    ) {
        Ok(Some(packed)) => {
            inputs.observe(outcome, finish, &packed);
            Some(encode(&packed.image, DdsTransfer::Linear))
        }
        Ok(None) => None,
        Err(error) => Some(Err(error.to_string())),
    }
}

struct PackedInputs<'a> {
    normal: Option<&'a LoadedTexture>,
    gloss: Option<&'a LoadedTexture>,
    specular: Option<&'a LoadedTexture>,
}

impl PackedInputs<'_> {
    fn smoothness(&self, finish: Option<SurfaceFinish>) -> Option<Smoothness<'_>> {
        self.normal
            .map(|normal| Smoothness::NormalAlpha(&normal.image))
            .or_else(|| {
                self.gloss.map(|gloss| match finish {
                    Some(_) => Smoothness::ExplicitRed(&gloss.image),
                    None => Smoothness::ExplicitRgb(&gloss.image),
                })
            })
    }

    fn observe(
        &self,
        outcome: &mut Outcome,
        finish: Option<SurfaceFinish>,
        packed: &MetallicRoughness,
    ) {
        outcome.texture_sources.extend(
            self.normal
                .iter()
                .map(|texture| texture.contribution(TextureComponents::Alpha)),
        );
        outcome.texture_sources.extend(
            self.gloss
                .iter()
                .map(|texture| texture.contribution(TextureComponents::Color)),
        );
        outcome.texture_sources.extend(
            self.specular
                .iter()
                .map(|texture| texture.colour_contribution(TextureComponents::Color)),
        );
        outcome.palette_use = match (
            self.specular.is_some(),
            finish.is_some() && packed.roughness,
        ) {
            (true, true) => TexturePaletteUse::SpecularAndFinish,
            (true, false) => TexturePaletteUse::Specular,
            (false, true) => TexturePaletteUse::Finish,
            (false, false) => TexturePaletteUse::None,
        };
        outcome.roughness = packed.roughness;
        outcome.metallic = packed.metallic;
    }
}

#[cfg(test)]
#[path = "texture_make_pixels/finish_channel_tests.rs"]
mod finish_channel_tests;
