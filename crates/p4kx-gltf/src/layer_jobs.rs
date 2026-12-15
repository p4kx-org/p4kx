// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_model::Material;

use crate::layer_plan::{self, Layered, export_layers};
use crate::surface_finish::SurfaceFinish;
use crate::texture_assemble::Wish;
use crate::texture_pixels::Tints;
use crate::texture_plan::{Job, Key};
use crate::texture_report::TextureRole;
use crate::texture_roles::{Source, Sources};

type Numbered = (usize, Job);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    BaseColour,
    Surface,
    LayerNormal,
    FallbackNormal,
    FactorySpecular,
    PrimaryFinish,
}

/// Reserves the image budget for base colours and their masks first, remapping material requests.
pub(crate) fn base_colours_first(jobs: Vec<Job>, wanted: &mut [Wish]) -> (Vec<Job>, Vec<usize>) {
    let primary: HashSet<usize> = wanted
        .iter()
        .flat_map(|wish| wish.jobs.into_iter().flatten().chain(wish.specular_colour))
        .collect();
    let fallbacks: HashSet<usize> = wanted
        .iter()
        .filter_map(|wish| wish.fallback)
        .filter(|job| !primary.contains(job))
        .collect();
    let finishes: HashSet<usize> = wanted
        .iter()
        .filter_map(|wish| wish.primary_finish)
        .filter(|job| !primary.contains(job))
        .collect();
    let rank = |at: usize, job: &Job| match job.key {
        _ if finishes.contains(&at) => Priority::PrimaryFinish,
        Key::Base { .. } | Key::LayerBase { .. } | Key::MetalBase { .. } => Priority::BaseColour,
        Key::FactoryBowSpecularColour { .. } => Priority::FactorySpecular,
        Key::LayerNormal { .. } => Priority::LayerNormal,
        _ if fallbacks.contains(&at) => Priority::FallbackNormal,
        _ => Priority::Surface,
    };
    let mut numbered: Vec<(Priority, Numbered)> = jobs
        .into_iter()
        .enumerate()
        .map(|(at, job)| (rank(at, &job), (at, job)))
        .collect();
    numbered.sort_by_key(|(rank, _)| *rank);
    let mut moved = vec![0; numbered.len()];
    for (new, (_, (old, _))) in numbered.iter().enumerate() {
        if let Some(target) = moved.get_mut(*old) {
            *target = new;
        }
    }
    for wish in wanted {
        for job in wish
            .jobs
            .iter_mut()
            .flatten()
            .chain(wish.primary_finish.iter_mut())
            .chain(wish.fallback.iter_mut())
            .chain(wish.specular_colour.iter_mut())
        {
            *job = moved.get(*job).copied().unwrap_or(*job);
        }
    }
    numbered
        .into_iter()
        .map(|(_, (old, job))| (job, old))
        .unzip()
}

/// Lists the image jobs whose success lets the exporter skip each fallback.
pub(crate) fn fallback_guards(wanted: &[Wish], len: usize) -> Vec<Vec<usize>> {
    let primary: HashSet<usize> = wanted
        .iter()
        .flat_map(|wish| wish.jobs.into_iter().flatten().chain(wish.specular_colour))
        .collect();
    let mut guards = vec![Vec::new(); len];
    for wish in wanted {
        let [base, normal, _, _] = wish.jobs;
        for (main, fallback) in [(base, wish.primary_finish), (normal, wish.fallback)] {
            if let Some(main) = main
                && let Some(fallback) = fallback.filter(|job| !primary.contains(job))
                && let Some(guard) = guards.get_mut(fallback)
                && !guard.contains(&main)
            {
                guard.push(main);
            }
        }
    }
    guards
}

/// Returns the job of the base colour image of `layered`, or when `normal` is set its normal
/// image, to which `own`, the material's own normal map, adds its slopes.
pub(crate) fn layer_job(
    layered: &Layered,
    normal: bool,
    own: Option<&Source>,
    tints: Tints,
) -> Job {
    let key = if normal {
        Key::LayerNormal {
            blend: layered.fingerprint(true),
            own: own.map(Source::identity),
        }
    } else {
        Key::LayerBase {
            blend: layered.fingerprint(false),
        }
    };
    Job {
        key,
        diffuse: None,
        normal: own.cloned(),
        specular: None,
        explicit_gloss: Vec::new(),
        tints,
        layered: Some(layered.clone()),
    }
}

/// The jobs of the base colour and the normal image of a layered material, and the texture files
/// its layers name that have no safe path.
pub(crate) type LayerJobs = (
    Option<Job>,
    Option<Job>,
    Option<Job>,
    Vec<(TextureRole, String)>,
);

/// Samples only the primary DDNA on surfaces whose vertex weights exclude all wear.
pub(crate) fn primary_finish(material: &Material) -> Option<Job> {
    let mut plan = layer_plan::layered_of(material)?;
    let [base, _] = plan.layers.as_mut_slice() else {
        return None;
    };
    let [source, trim] = material.layers.as_slice() else {
        return None;
    };
    if base.at != 0
        || base.finish.is_some()
        || !base.normal.as_ref()?.0.gloss
        || !source.surface.as_ref()?.is_layer_shader()
        || !trim.surface.as_ref()?.is_layer_shader()
        || !source.attribute("Name")?.eq_ignore_ascii_case("Primary")
        || !trim.attribute("Name")?.eq_ignore_ascii_case("Secondary")
        || !material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "SECONDARY_LAYER")
        || !material.textures.is_empty()
    {
        return None;
    }
    base.finish = Some(SurfaceFinish::layer(source));
    base.share = 1.0;
    let tints = Tints {
        diffuse: base.colour,
        specular: base.specular,
        decal: None,
    };
    plan.layers.truncate(1);
    Some(finish_job(plan, tints))
}

fn finish_job(layered: Layered, tints: Tints) -> Job {
    Job {
        key: Key::LayerFinish {
            blend: layered.finish_fingerprint(),
        },
        diffuse: None,
        normal: None,
        specular: None,
        explicit_gloss: Vec::new(),
        tints,
        layered: Some(layered),
    }
}

/// Plans layered colour, normal and finish images.
pub(crate) fn layer_jobs(material: &Material, found: &Sources, tints: Tints) -> LayerJobs {
    let Some(layered) = export_layers(material, found.diffuse.as_ref()) else {
        return (None, None, None, Vec::new());
    };
    (
        layered
            .has_colour_map()
            .then(|| layer_job(&layered, false, None, tints)),
        (layered.macro_ao.is_none() && layered.has_normal())
            .then(|| layer_job(&layered, true, found.normal.as_ref(), tints)),
        (layered.macro_ao.is_none()
            && (layered.has_sampled_finish() || layered.has_specular_map()))
        .then(|| finish_job(layered.clone(), tints)),
        layered.refused,
    )
}
