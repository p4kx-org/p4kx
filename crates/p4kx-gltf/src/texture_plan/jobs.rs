// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Material;

use crate::factory_bow_reflectance;
use crate::layer_jobs::layer_jobs;
use crate::material_alpha::{decal_mask, uses_alpha};
use crate::shading::{is_dark_metal, shading};
use crate::texture_loader::TextureLoader;
use crate::texture_pixels::Tints;
use crate::texture_report::TextureRole;
use crate::texture_roles::{
    Source, Sources, draws_by_opacity_map, explicit_gloss_sources, reflects_without_diffuse,
    sources_with,
};

use super::{BaseAlpha, Failure, Job, Key, LayerUse, Wanted};

const NEUTRAL: [u8; 3] = [u8::MAX; 3];

pub(super) struct Jobs {
    pub(super) images: Wanted,
    pub(super) specular_colour: Option<usize>,
    pub(super) fallback: Option<usize>,
    pub(super) refused: Vec<Failure>,
}

fn quantise(colour: [f32; 3]) -> [u8; 3] {
    colour.map(|channel| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the channel is between 0 and 1"
        )]
        let byte = (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
        byte
    })
}

fn refusals(refused: &[(TextureRole, String)]) -> Vec<Failure> {
    refused
        .iter()
        .map(|(role, file)| Failure {
            role: *role,
            file: file.clone(),
            reason: crate::texture_roles::REFUSED.to_owned(),
        })
        .collect()
}

fn tints_of(material: &Material) -> Tints {
    let shade = shading(material);
    Tints {
        diffuse: shade.diffuse.map(|channel| channel.clamp(0.0, 1.0)),
        specular: shade.specular.map(|channel| channel.clamp(0.0, 1.0)),
        decal: material
            .decal_colours
            .map(|colours| colours.map(|colour| colour.map(|channel| channel.clamp(0.0, 1.0)))),
    }
}

fn flat_macro_scale(material: &Material, diffuse: &Source, has_specular: bool) -> Option<u32> {
    if has_specular || !material.layers.iter().any(|layer| layer.surface.is_some()) {
        return None;
    }
    crate::layer_plan::macro_scale(material, diffuse)
        .filter(|scale| scale.to_bits() != 1.0_f32.to_bits())
        .map(f32::to_bits)
}

/// Returns the job of the base colour image of the diffuse map `diffuse` of `material`, with the
/// specular map of `found`, if any.
fn base_job(
    material: &Material,
    (found, diffuse): (&Sources, &Source),
    specular: Option<(String, [u8; 3])>,
    tints: Tints,
    refused: &mut Vec<Failure>,
) -> Option<Job> {
    let mask = if let Some(file) = decal_mask(material) {
        let Some(path) = crate::texture_roles::canonical(file) else {
            refused.push(Failure {
                role: TextureRole::Diffuse,
                file: file.to_owned(),
                reason: crate::texture_roles::REFUSED.to_owned(),
            });
            return None;
        };
        Some(Box::new(Source {
            path,
            file: file.to_owned(),
            gloss: false,
            opacity: false,
        }))
    } else {
        None
    };
    let iris = material.shader.eq_ignore_ascii_case("Eye") && !diffuse.opacity;
    let specular = specular.filter(|_| !iris);
    let tint = if specular.is_some() || iris {
        quantise(tints.diffuse)
    } else {
        NEUTRAL
    };
    Some(Job {
        key: Key::Base {
            mask,
            diffuse: diffuse.identity(),
            macro_scale_bits: flat_macro_scale(material, diffuse, specular.is_some()),
            specular,
            tint,
            decal: tints
                .decal
                .filter(|_| diffuse.opacity)
                .map(|colours| colours.map(quantise)),
            alpha: if iris {
                BaseAlpha::Iris
            } else if material.masked_decal_opacity().is_some() {
                BaseAlpha::Clip {
                    cutoff_bits: material.alpha_test.to_bits(),
                }
            } else if diffuse.opacity || uses_alpha(material) {
                BaseAlpha::Keep
            } else {
                BaseAlpha::Opaque
            },
            opacity_source: diffuse.opacity,
        },
        diffuse: Some(diffuse.clone()),
        normal: None,
        specular: found.specular.as_ref().filter(|_| !iris).cloned(),
        explicit_gloss: Vec::new(),
        tints,
        layered: None,
    })
}

/// Opaque metal reflectance supplies both colour and a constant metal factor.
fn take_reflection(material: &Material, maps: &mut Sources) -> Option<Source> {
    match &maps.diffuse {
        None => {
            let reflection = maps.specular.take()?;
            (material.layers.is_empty()
                && reflects_without_diffuse(material)
                && is_dark_metal(material)
                && !uses_alpha(material))
            .then_some(reflection)
        }
        Some(source) if source.opacity => {
            maps.specular = None;
            None
        }
        Some(_) if crate::colour_samples::shared_metal(material, maps) => {
            maps.diffuse = None;
            maps.specular.take()
        }
        Some(_) => None,
    }
}

fn metal_base(source: Option<Source>, tints: Tints) -> Option<Job> {
    let specular = source?;
    Some(Job {
        key: Key::MetalBase {
            specular: specular.identity(),
        },
        diffuse: None,
        normal: None,
        specular: Some(specular),
        explicit_gloss: Vec::new(),
        tints,
        layered: None,
    })
}

fn normal_job(normal: &Source, tints: Tints) -> Job {
    Job {
        key: Key::Normal {
            normal: normal.identity(),
        },
        diffuse: None,
        normal: Some(normal.clone()),
        specular: None,
        explicit_gloss: Vec::new(),
        tints,
        layered: None,
    }
}

/// Registers material images and reports refused paths.
pub(super) fn jobs_of(
    material: &Material,
    layers: LayerUse,
    approximate_factory_bow: bool,
    loader: &dyn TextureLoader,
    add: &mut impl FnMut(Job) -> usize,
) -> Jobs {
    let mut found = sources_with(material, draws_by_opacity_map(material));
    if crate::colour_samples::partial_metal_share(material).is_some() {
        found.diffuse = None;
    }
    let reflection = take_reflection(material, &mut found);
    let explicit_gloss = explicit_gloss_sources(material, &mut found.refused);
    if explicit_gloss.is_empty()
        && let Some(normal) = &mut found.normal
    {
        normal.select_split_gloss(loader);
    }
    let mut refused = refusals(&found.refused);
    let tints = tints_of(material);
    let specular_key = found
        .specular
        .as_ref()
        .map(|specular| (specular.identity(), quantise(tints.specular)));
    let (layer_base, layer_normal, layer_finish, layer_refused) =
        layer_jobs(material, &found, tints, layers, loader);
    refused.extend(refusals(&layer_refused));
    let base = match (&found.diffuse, layer_base) {
        (_, Some(layered)) => Some(add(layered)),
        (Some(diffuse), None) => base_job(
            material,
            (&found, diffuse),
            specular_key.clone(),
            tints,
            &mut refused,
        )
        .map(&mut *add),
        (None, None) => metal_base(reflection, tints).map(&mut *add),
    };
    let plain_normal = found
        .normal
        .as_ref()
        .map(|normal| add(normal_job(normal, tints)));
    let (normal, fallback) = layer_normal.map_or((plain_normal, None), |layered| {
        (Some(add(layered)), plain_normal)
    });
    let packed = layer_finish.map(&mut *add).or_else(|| {
        crate::texture_finish_plan::own_packed(
            material,
            &found,
            explicit_gloss,
            specular_key,
            tints,
        )
        .map(&mut *add)
    });
    let emissive = crate::mapped_emission::job(material, tints, &mut refused).map(&mut *add);
    let specular_colour = approximate_factory_bow
        .then(|| factory_bow_reflectance::job(material, tints))
        .flatten()
        .map(add);
    Jobs {
        images: [base, normal, packed, emissive],
        specular_colour,
        fallback,
        refused,
    }
}
