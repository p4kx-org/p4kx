// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use p4kx_extraction::{ArchiveDefaultMaterial, ModelArchiveSource};
use p4kx_model::Model;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

mod hull;
mod javelin_geometry;
mod javelin_materials;
mod libraries;
mod slots;

pub(crate) use hull::RoomHull;

use self::libraries::Libraries;
use super::classes::ClassLookup;
use super::files::{mounted_model, path_key};
use super::walk::{Placement, Walked};
use super::{InteriorOptions, InteriorPart, InteriorProgress, InteriorWatch, model_vertices};
use crate::build::file_key;
use crate::build_palettes::Palettes;
use crate::{ArchiveModels, AssemblyError, Issue, IssueKind, ModelFailure, ModelProvider};

/// The most distinct model files read at once before the vertex budget is checked again.
const WAVE: usize = 256;

type Key = (usize, String);
type Read = Result<crate::ProvidedModel, ModelFailure>;

struct Loaded {
    entry: String,
    model: Arc<Model>,
    archive_sources: Arc<[ModelArchiveSource]>,
}

enum Outcome {
    Loaded(Loaded),
    Failed { missing: bool, reason: String },
    NotRead,
}

/// Reads the model of every model part and the material library it draws with, each distinct
/// file once per detail level and in parallel, looking in the part's container first and then in the containers
/// around it; fills the parts in and lists what could not be read. The models of the first layer,
/// the game's Archive, are read through `shared` when given.
pub(super) fn attach(
    walked: &mut Walked<'_>,
    options: &InteriorOptions,
    watch: &InteriorWatch<'_>,
    classes: Option<&dyn ClassLookup>,
    shared: Option<&dyn ModelProvider>,
    hull: Option<RoomHull>,
) -> Result<Option<Arc<ArchiveDefaultMaterial>>, AssemblyError> {
    let providers: Vec<ArchiveModels<'_>> = (0..walked.layers.len())
        .filter_map(|layer| walked.layers.get(layer))
        .map(ArchiveModels::new)
        .collect();
    let resolved = resolve(walked, &providers, watch)?;
    let mut files: Vec<(Key, String)> = Vec::new();
    let mut seen = HashSet::new();
    for (key, path) in resolved.iter().flatten() {
        if seen.insert(key.clone()) {
            files.push((key.clone(), path.clone()));
        }
    }
    let mut outcomes = read_models(&files, &providers, (options, watch), shared)?;
    let root = providers
        .first()
        .map(|provider| provider as &dyn ModelProvider);
    let libraries = Libraries::read(&walked.placements, &resolved, &outcomes, &providers, watch)?;
    if let (Some(hull), Some(provider)) = (hull, shared.or(root)) {
        let issues = hull.select_levels(
            walked,
            &resolved,
            &mut outcomes,
            (provider, &libraries),
            options.max_vertices,
            watch,
        )?;
        walked.issues.extend(issues);
    }
    let mut fill = Fill {
        outcomes,
        libraries,
        palettes: Palettes::new(classes.map(ClassLookup::palettes)),
        max_vertices: options.max_vertices,
        reported: HashSet::new(),
        issues: Vec::new(),
    };
    for (placement, found) in walked.placements.iter().zip(&resolved) {
        if watch.is_cancelled() {
            return Err(AssemblyError::Cancelled);
        }
        if let Some(part) = walked.parts.get_mut(placement.part) {
            fill.part(part, placement, found.as_ref().map(|(key, _)| key));
            if part.model.is_some()
                && let Some((_, selected)) = found
            {
                javelin_geometry::orient(part, selected);
            }
        }
    }
    walked.issues.extend(fill.issues);
    let Some(root) = root else { return Ok(None) };
    Ok(super::default_material::resolve(
        &walked.parts,
        shared.unwrap_or(root),
    ))
}

/// The models and libraries that were read, and the issues found while handing them to parts.
struct Fill<'p> {
    outcomes: HashMap<Key, Outcome>,
    libraries: Libraries,
    palettes: Palettes<'p>,
    max_vertices: usize,
    reported: HashSet<(String, String)>,
    issues: Vec<Issue>,
}

impl Fill<'_> {
    fn note(&mut self, container: &str, name: &str, kind: IssueKind) {
        if self
            .reported
            .insert((container.to_owned(), format!("{name}|{kind}")))
        {
            self.issues.push(Issue {
                path: container.to_owned(),
                name: name.to_owned(),
                kind,
            });
        }
    }

    fn part(&mut self, part: &mut InteriorPart, placement: &Placement, key: Option<&Key>) {
        let container: &str = &placement.container;
        let path = part.model_path.clone().unwrap_or_default();
        let name = part.name.clone();
        let Some(key) = key else {
            self.note(container, &name, IssueKind::GeometryMissing { path });
            return;
        };
        let kind = match self.outcomes.get(key) {
            Some(Outcome::Loaded(loaded)) => {
                part.model = Some(Arc::clone(&loaded.model));
                part.model_archive_sources = Arc::clone(&loaded.archive_sources);
                part.materials = self.libraries.for_placement(key.0, loaded, placement);
                let (palette, palette_issues) = self.palettes.of_named_observed(
                    placement.palette.as_ref(),
                    (&part.materials.status, part.materials.origins.library()),
                );
                part.palette = palette;
                let problem = slots::problem(part.materials(), &loaded.model);
                for kind in palette_issues {
                    self.note(container, &name, kind);
                }
                match problem {
                    Some(reason) => IssueKind::MaterialLibrary { reason },
                    None => return,
                }
            }
            Some(Outcome::Failed { missing: true, .. }) => IssueKind::GeometryMissing { path },
            Some(Outcome::Failed { reason, .. }) => IssueKind::GeometryUnreadable {
                path,
                reason: reason.clone(),
            },
            Some(Outcome::NotRead) | None => IssueKind::TooManyVertices {
                limit: self.max_vertices,
            },
        };
        self.note(container, &name, kind);
    }
}

/// Returns the source layer and readable model path for each placement, if present.
fn resolve(
    walked: &Walked<'_>,
    providers: &[ArchiveModels<'_>],
    watch: &InteriorWatch<'_>,
) -> Result<Vec<Option<(Key, String)>>, AssemblyError> {
    let mut cache: HashMap<(usize, String), Option<usize>> = HashMap::new();
    walked
        .placements
        .iter()
        .map(|placement| {
            if watch.is_cancelled() {
                return Err(AssemblyError::Cancelled);
            }
            let Some(path) = walked
                .parts
                .get(placement.part)
                .and_then(|part| part.model_path.as_deref())
            else {
                return Ok(None);
            };
            let last = placement.chain.last().copied().unwrap_or_default();
            let mut find = |candidate: &str| {
                let file = file_key(candidate);
                let layer =
                    *cache.entry((last, file.clone())).or_insert_with(|| {
                        placement.chain.iter().rev().copied().find(|&layer| {
                            providers.get(layer).is_some_and(|p| p.contains(candidate))
                        })
                    });
                layer.map(|layer| ((layer, file), candidate.to_owned()))
            };
            Ok(find(path)
                .or_else(|| without_repeated_data(path).and_then(&mut find))
                .or_else(|| {
                    let provider = providers.get(last)?;
                    let local = mounted_model(provider.archive, path)?;
                    let entry = provider.entry_of(&local)?;
                    (path_key(&entry) == local).then_some(((last, local), entry))
                })
                .or_else(|| {
                    let replacement = javelin_geometry::counterpart(path)?;
                    find(&replacement).filter(|((layer, _), _)| *layer == 0)
                }))
        })
        .collect()
}

fn without_repeated_data(path: &str) -> Option<&str> {
    let path = path.trim_start_matches(['/', '\\']);
    let (first, rest) = path.split_once(['/', '\\'])?;
    let (second, relative) = rest.split_once(['/', '\\'])?;
    (first.eq_ignore_ascii_case("data")
        && second.eq_ignore_ascii_case("data")
        && super::files::is_plain(path))
    .then_some(relative)
}

/// Reads the models of `wave` in parallel; once `watch` asks to stop, the files not yet read come
/// back as missing, for the caller to drop.
fn read_wave(
    wave: &[(Key, String)],
    providers: &[ArchiveModels<'_>],
    (options, watch): (&InteriorOptions, &InteriorWatch<'_>),
    shared: Option<&dyn ModelProvider>,
) -> Vec<(Key, Read)> {
    wave.par_iter()
        .map(|(key, path)| {
            if watch.is_cancelled() {
                return (key.clone(), Err(ModelFailure::Missing));
            }
            let read = match (key.0, shared) {
                (0, Some(shared)) => shared.model(path, options.lod),
                _ => providers
                    .get(key.0)
                    .ok_or(ModelFailure::Missing)
                    .and_then(|provider| provider.model(path, options.lod)),
            };
            (key.clone(), read)
        })
        .collect()
}

fn read_models(
    files: &[(Key, String)],
    providers: &[ArchiveModels<'_>],
    (options, watch): (&InteriorOptions, &InteriorWatch<'_>),
    shared: Option<&dyn ModelProvider>,
) -> Result<HashMap<Key, Outcome>, AssemblyError> {
    let mut outcomes: HashMap<Key, Outcome> = HashMap::new();
    let mut total = 0_usize;
    for wave in files.chunks(WAVE) {
        if watch.is_cancelled() {
            return Err(AssemblyError::Cancelled);
        }
        watch.report(InteriorProgress::Models {
            done: outcomes.len(),
            total: files.len(),
        });
        if total >= options.max_vertices {
            break;
        }
        for (key, result) in read_wave(wave, providers, (options, watch), shared) {
            let outcome = match result {
                Ok(crate::ProvidedModel {
                    entry,
                    model,
                    archive_sources,
                    ..
                }) => {
                    let count = model_vertices(&model);
                    if total.saturating_add(count) > options.max_vertices {
                        Outcome::NotRead
                    } else {
                        total += count;
                        Outcome::Loaded(Loaded {
                            entry,
                            model: Arc::new(model),
                            archive_sources,
                        })
                    }
                }
                Err(ModelFailure::Missing) => Outcome::Failed {
                    missing: true,
                    reason: String::new(),
                },
                Err(ModelFailure::Fatal(source)) => return Err(AssemblyError::Provider(source)),
                Err(other) => Outcome::Failed {
                    missing: false,
                    reason: other.to_string(),
                },
            };
            outcomes.insert(key, outcome);
        }
        if watch.is_cancelled() {
            return Err(AssemblyError::Cancelled);
        }
    }
    watch.report(InteriorProgress::Models {
        done: files.len(),
        total: files.len(),
    });
    Ok(outcomes)
}
