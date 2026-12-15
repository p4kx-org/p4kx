// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_texture::{DdsTransfer, RgbaImage, write_png_with_transfer};
use rayon::prelude::*;

use crate::layer_fallback::IntactBase;
use crate::layer_make::{make_base as make_base_layers, make_normal as make_normal_layers};
use crate::texture_budget::{Tally, Verdict};
use crate::texture_cache::{Decoded, MAX_HELD_PIXELS, PreparedTextureJob, SourceStore};
use crate::texture_loader::{LoadedTexture, TextureLoadError, TextureLoader};
use crate::texture_origins::{TexturePaletteUse, TextureReadUse};
use crate::texture_plan::{BaseAlpha, EncodedImage, Failure, Job, Key, MAX_TEXTURE_IMAGES};
use crate::texture_report::TextureRole;
use crate::texture_roles::Source;

pub(crate) use crate::texture_budget::Budget;

#[path = "texture_make_pixels.rs"]
mod pixels;
use pixels::{make_base, make_normal, make_packed};

#[cfg(test)]
mod tests;

const PARALLEL_IMAGES: usize = 4;
const TOO_LARGE: &str = "the textures of this layered image would decode more than 2^27 pixels together; use a higher --texture-mip";
const OVER_BUDGET: &str =
    "the images of this export would exceed the budget; use a higher --texture-mip";

/// What making one image came to.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag says one thing about the image that the glTF material needs"
)]
pub(crate) struct Outcome {
    pub(crate) image: Option<EncodedImage>,
    /// For a base colour image: whether the material's colours are in it.
    pub(crate) tinted: bool,
    pub(crate) minimum_alpha: Option<u8>,
    pub(crate) intact_base: Option<[f32; 3]>,
    /// For a base colour image: whether it is blended of the layers of a layered material.
    pub(crate) layered: bool,
    /// For a metallic-roughness image: whether it carries the roughness.
    pub(crate) roughness: bool,
    /// For a metallic-roughness image: whether it carries the metalness.
    pub(crate) metallic: bool,
    pub(crate) failures: Vec<Failure>,
    pub(crate) texture_sources: Vec<TextureReadUse>,
    pub(crate) material_layers: Vec<usize>,
    pub(crate) palette_use: TexturePaletteUse,
}

impl Outcome {
    fn pixels(&self) -> Option<u64> {
        self.image
            .as_ref()
            .map(|image| u64::from(image.width) * u64::from(image.height))
    }
}

/// Makes the image of every job, a few at a time to bound the memory of decoded textures; an
/// image that would exceed `budget` is dropped and its job fails, like every job after it.
///
/// The budget is checked against the header sizes before a job decodes anything, when the loader
/// gives them, and against the image made otherwise. The sources of a group of jobs are decoded
/// once however many of its jobs use them, and those the next group needs stay in memory up to a
/// pixel cap. A group is at most four jobs, fewer when the distinct sources of the jobs would
/// decode more than the decode limit together, by their headers; a source whose size is unknown
/// or unreadable counts for the whole limit. The sources in memory therefore never exceed the
/// decode limit plus the held cap, whatever the loader allows per texture, unless one job alone
/// needs more.
///
/// `guards[n]` lists the jobs, all numbered below `n`, whose images make job `n` unneeded: job
/// `n` is skipped, taking no image slot and no decode, when every one of them made an image. A
/// group ends before a guarded job whose guards are still to be made.
pub(crate) fn run_guarded(
    jobs: &[Job],
    mip: u32,
    loader: &dyn TextureLoader,
    budget: Budget,
    guards: &[Vec<usize>],
) -> Vec<Outcome> {
    let store = SourceStore::new(loader, mip, MAX_HELD_PIXELS);
    run_with_guards(jobs, store, budget, guards)
}

fn guarded_len(guards: &[Vec<usize>], start: usize, len: usize) -> usize {
    (1..len)
        .find(|at| {
            guards
                .get(start + at)
                .is_some_and(|guard| guard.iter().any(|job| *job >= start))
        })
        .unwrap_or(len)
}

#[cfg(test)]
pub(crate) fn run(
    jobs: &[Job],
    mip: u32,
    loader: &dyn TextureLoader,
    budget: Budget,
) -> Vec<Outcome> {
    run_guarded(jobs, mip, loader, budget, &[])
}

#[cfg(test)]
fn run_with(jobs: &[Job], store: SourceStore<'_>, budget: Budget) -> Vec<Outcome> {
    run_with_guards(jobs, store, budget, &[])
}

fn unneeded(key: &Key, guard: &[usize], outcomes: &[Outcome]) -> bool {
    !guard.is_empty()
        && guard.iter().all(|index| {
            outcomes.get(*index).is_some_and(|outcome| match key {
                Key::LayerFinish { .. } => outcome.intact_base.is_none(),
                _ => outcome.image.is_some(),
            })
        })
}

fn settle(job: &Job, outcome: Outcome, tally: &mut Tally) -> Outcome {
    match outcome.pixels() {
        Some(size) if !tally.fits(size) => refused(
            job,
            if tally.images_spent() {
                spent_reason()
            } else {
                OVER_BUDGET.to_owned()
            },
        ),
        Some(size) => {
            tally.take(size);
            outcome
        }
        None => outcome,
    }
}

fn plan_chunk(
    chunk: &[PreparedTextureJob<'_>],
    guards: &[Vec<usize>],
    outcomes: &[Outcome],
    tally: &mut Tally,
    store: &mut SourceStore<'_>,
) -> Vec<Verdict> {
    let start = outcomes.len();
    chunk
        .iter()
        .enumerate()
        .map(|(at, job)| {
            let skip = guards
                .get(start + at)
                .is_some_and(|guard| unneeded(&job.job().key, guard, outcomes));
            if job.needs_image() && !skip {
                tally.plan(job.job(), store)
            } else {
                Verdict::Skipped
            }
        })
        .collect()
}

fn run_with_guards(
    declared: &[Job],
    mut store: SourceStore<'_>,
    budget: Budget,
    guards: &[Vec<usize>],
) -> Vec<Outcome> {
    let mut tally = Tally::new(budget);
    let mut outcomes: Vec<Outcome> = Vec::with_capacity(declared.len());
    let mut jobs: Vec<_> = declared
        .iter()
        .map(|job| store.admit_layer_maps(job))
        .collect();
    let mut rest = jobs.as_mut_slice();
    while !rest.is_empty() {
        let start = outcomes.len();
        let group_len = store.group_len(rest.iter().map(PreparedTextureJob::job), PARALLEL_IMAGES);
        let len = guarded_len(guards, start, group_len);
        let (chunk, after) = rest.split_at_mut(len);
        let next = after.get(..PARALLEL_IMAGES).unwrap_or(after);
        let verdicts = plan_chunk(chunk, guards, &outcomes, &mut tally, &mut store);
        let decoded = store.prepare(
            chunk
                .iter()
                .zip(&verdicts)
                .filter(|(_, verdict)| verdict.runs())
                .map(|(job, _)| job.job()),
        );
        let made: Vec<Option<Outcome>> = chunk
            .par_iter()
            .zip(&verdicts)
            .map(|(job, verdict)| verdict.runs().then(|| make(job.job(), &decoded)))
            .collect();
        for verdict in &verdicts {
            if let Verdict::Reserved(size) = verdict {
                tally.give_back(*size);
            }
        }
        for ((prepared, verdict), outcome) in chunk.iter_mut().zip(verdicts).zip(made) {
            let job = prepared.job();
            let attempted = verdict.runs() || matches!(verdict, Verdict::Failed(_));
            let outcome = job_outcome(job, outcome, verdict);
            let mut outcome = settle(job, outcome, &mut tally);
            if attempted && outcome.image.is_none() && matches!(job.key, Key::LayerBase { .. }) {
                outcome.intact_base = declared
                    .get(outcomes.len())
                    .and_then(|job| job.layered.as_ref())
                    .and_then(IntactBase::of)
                    .and_then(|intact| intact.colour(&store, &decoded));
            }
            outcome.failures.append(&mut prepared.failures);
            outcomes.push(outcome);
        }
        store.keep(decoded, next.iter().map(PreparedTextureJob::job));
        rest = after;
    }
    outcomes
}

fn job_outcome(job: &Job, outcome: Option<Outcome>, verdict: Verdict) -> Outcome {
    match (outcome, verdict) {
        (Some(outcome), _) => outcome,
        (None, Verdict::Failed(failure)) => Outcome {
            failures: vec![failure],
            ..Outcome::default()
        },
        (None, Verdict::Skipped) => Outcome::default(),
        (None, Verdict::Spent) => refused(job, spent_reason()),
        (None, Verdict::TooLarge) => refused(job, TOO_LARGE.to_owned()),
        (None, _) => refused(job, OVER_BUDGET.to_owned()),
    }
}

fn spent_reason() -> String {
    format!(
        "the images of this export are as many as allowed ({MAX_TEXTURE_IMAGES}), so this one is left out"
    )
}

fn refused(job: &Job, reason: String) -> Outcome {
    Outcome {
        failures: job
            .primary()
            .map(|(role, source)| Failure {
                role,
                file: job.file_of(source),
                reason,
            })
            .into_iter()
            .collect(),
        ..Outcome::default()
    }
}

pub(crate) fn load(
    decoded: &Decoded,
    role: TextureRole,
    source: Option<&Source>,
    failures: &mut Vec<Failure>,
) -> Option<Arc<LoadedTexture>> {
    let source = source?;
    let loaded = decoded.get(&source.path).cloned().unwrap_or_else(|| {
        Err(TextureLoadError::Unreadable(
            "the texture was not prepared".to_owned(),
        ))
    });
    match loaded {
        Ok(texture) => Some(texture),
        Err(error) => {
            failures.push(Failure {
                role,
                file: source.file.clone(),
                reason: error.to_string(),
            });
            None
        }
    }
}

pub(crate) fn image_transfer_extras(image: &EncodedImage) -> gltf_json::extras::Extras {
    let inputs: Vec<_> = image
        .sources
        .iter()
        .map(|source| {
            let mut value = serde_json::Map::from_iter([
                (
                    "declared".to_owned(),
                    serde_json::json!(source.declared_transfer),
                ),
                (
                    "colour_encoding".to_owned(),
                    serde_json::json!(source.transfer),
                ),
            ]);
            if let Some(association) = source.alpha_association {
                value.insert(
                    "alpha_association".to_owned(),
                    serde_json::json!(association),
                );
            }
            if source.alpha_transform != p4kx_texture::DdsAlphaTransform::Preserve {
                value.insert(
                    "alpha_transform".to_owned(),
                    serde_json::json!(source.alpha_transform),
                );
            }
            value
        })
        .collect();
    serde_json::value::to_raw_value(&serde_json::json!({
        "p4kx_transfer": { "output": image.transfer, "inputs": inputs },
    }))
    .ok()
}

pub(crate) fn encode(image: &RgbaImage, transfer: DdsTransfer) -> Result<EncodedImage, String> {
    let mut png = Vec::new();
    let tag = if transfer == DdsTransfer::Srgb {
        transfer
    } else {
        DdsTransfer::Unknown
    };
    write_png_with_transfer(image, tag, &mut png).map_err(|error| error.to_string())?;
    Ok(EncodedImage {
        png,
        width: image.width(),
        height: image.height(),
        transfer,
        sources: Vec::new(),
    })
}

/// The image a job made, or why it could not be made; `None` when there was nothing to make it
/// of, because the textures failed to load, which `failures` records.
pub(crate) type Made = Option<Result<EncodedImage, String>>;

fn make(job: &Job, decoded: &Decoded) -> Outcome {
    let mut outcome = Outcome::default();
    let mut failures = Vec::new();
    let made = match &job.key {
        Key::Base {
            macro_scale_bits: Some(bits),
            ..
        } => pixels::make_flat_macro(
            job,
            f32::from_bits(*bits),
            decoded,
            &mut outcome,
            &mut failures,
        ),
        Key::Base { alpha, .. } => make_base(job, *alpha, decoded, &mut outcome, &mut failures),
        Key::MetalBase { .. } | Key::Emissive { .. } => {
            make_base(job, BaseAlpha::Opaque, decoded, &mut outcome, &mut failures)
        }
        Key::Normal { .. } => make_normal(job, decoded, &mut outcome, &mut failures),
        Key::MetallicRoughness { .. } => make_packed(job, decoded, &mut outcome, &mut failures),
        Key::LayerBase { .. } => make_base_layers(job, decoded, &mut outcome, &mut failures),
        Key::FactoryBowSpecularColour { level_scale, .. } => crate::factory_bow_reflectance::make(
            job,
            *level_scale,
            decoded,
            &mut outcome,
            &mut failures,
        ),
        Key::LayerNormal { .. } => make_normal_layers(job, decoded, &mut outcome, &mut failures),
        Key::LayerFinish { .. } => {
            crate::layer_finish::make(job, decoded, &mut outcome, &mut failures)
        }
    };
    match made {
        Some(Ok(mut image)) => {
            image.sources = outcome
                .texture_sources
                .iter()
                .filter(|source| source.components != crate::TextureComponents::Dimensions)
                .copied()
                .collect();
            outcome.image = Some(image);
        }
        Some(Err(reason)) => {
            if let Some((role, source)) = job.primary() {
                failures.push(Failure {
                    role,
                    file: job.file_of(source),
                    reason,
                });
            }
        }
        None => {}
    }
    outcome.failures = failures;
    outcome
}
