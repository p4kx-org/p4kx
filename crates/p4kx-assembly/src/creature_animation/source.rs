// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_extraction::{
    AnimationChoice, AnimationSet, ConversionError, EvidenceMode, EvidenceStatus, SourceLocation,
};

use super::database::{self, Clips, DatabaseProblem, NameSelector};
use super::owner::{
    self, CdfModel, CreatureAnimationSourceReport, OwnerInputs, ParameterRoute, SelectionInputs,
};
use super::{clip_files, files};
use crate::cdf::{self, MAX_CDF_BYTES};
use crate::creature_rig;
use crate::gear_clip::{self, ChrParams, MAX_CHRPARAMS_BYTES, MAX_PARAM_SOURCES};
use crate::{ArchiveModels, Assembly, EntityNode, Issue, IssueKind, ModelFailure};

/// The clips of a creature Entity, read from the Archive, and what kept some from being read.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct CreatureClips {
    /// The clips the Entity's animation database names that were found, as read by
    /// [`ArchiveModels::animations`].
    pub set: AnimationSet,
    /// Original Entity route and selected physical clip contributors.
    pub sources: Option<CreatureAnimationSourceReport>,
    /// What could not be found or read, as [`IssueKind::AnimationsUnavailable`] of the root Entity,
    /// whose [`Issue::path`] is empty.
    pub issues: Vec<Issue>,
}

/// Creature animations and read failures without a source or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
pub struct CreatureClipValues {
    /// Preview clips, source file names and unread rows in normal selection order.
    /// Use [`creature_animations`] for export because these values carry no source report.
    pub set: AnimationSet,
    /// Problems finding or reading animation inputs for the root Entity.
    pub issues: Vec<Issue>,
    /// Source and dependency assessment status, including empty selections.
    pub evidence: EvidenceStatus,
}

/// Reads the creature's selected clips without recording physical sources or field locations.
///
/// # Errors
/// Returns the same animation read errors as [`creature_animations`].
pub fn creature_animation_values(
    models: &ArchiveModels<'_>,
    assembly: &Assembly,
    node: &EntityNode,
) -> Result<CreatureClipValues, ConversionError> {
    let clips = read(models, assembly, node, EvidenceMode::ValuesOnly)?;
    Ok(CreatureClipValues {
        set: clips.set,
        issues: clips.issues,
        evidence: EvidenceStatus::Unassessed,
    })
}

/// Reads the clips the animation database of the creature `node` names, from the folders and the
/// track databases the parameter file of its skeleton lists.
///
/// A clip is found by its file name without extension. A name no folder has a clip for, such as a
/// blend space, is skipped. Nothing is read, and no issue is listed, when `assembly` writes no
/// skinned creature (see [`Assembly::write_glb_with`]) or `node` names no animation database.
///
/// # Errors
///
/// Returns the [`ConversionError`] of an animation file that exists and cannot be read.
pub fn creature_animations(
    models: &ArchiveModels<'_>,
    assembly: &Assembly,
    node: &EntityNode,
) -> Result<CreatureClips, ConversionError> {
    read(models, assembly, node, EvidenceMode::Checked)
}

fn read(
    models: &ArchiveModels<'_>,
    assembly: &Assembly,
    node: &EntityNode,
    mode: EvidenceMode,
) -> Result<CreatureClips, ConversionError> {
    let (Some(database), Some(geometry)) = (
        node.animation_database.as_ref(),
        assembly.root().and_then(|root| root.geometry()),
    ) else {
        return Ok(CreatureClips::default());
    };
    let skinned = assembly.parts.iter().any(|part| {
        part.model
            .as_deref()
            .is_some_and(|model| creature_rig::is_skinned(model, assembly.lod))
    });
    if !skinned
        || creature_rig::skeleton_of(&assembly.parts, &assembly.issues, assembly.lod).is_none()
    {
        return Ok(CreatureClips::default());
    }
    let mut reasons = Vec::new();
    let database_path = database.authored().trim();
    let mut result = CreatureClips::default();
    match parameters(models, geometry, mode) {
        Ok((params, route)) => {
            let folders: Vec<&str> = params.folders.iter().map(String::as_str).collect();
            let selection = select(models, database_path, &params, &folders, mode, &mut reasons);
            let searched = selection.is_some();
            let owner = route.as_ref().map(|parameters| OwnerInputs {
                forge: node
                    .forge_origin
                    .as_deref()
                    .filter(|origin| origin.matches_archive(models.archive)),
                database,
                geometry,
                geometry_field: geometry_field(assembly, node),
                parameters,
            });
            result = selection
                .unwrap_or_default()
                .resolve(models, &folders, owner.as_ref())?;
            if searched && result.set.animations.is_empty() {
                reasons.push(format!(
                    "no clip of the animation database {database_path} is in the animation folders of the skeleton"
                ));
            }
        }
        Err(reason) => reasons.push(reason),
    }
    result.issues = reasons
        .into_iter()
        .map(|reason| Issue {
            path: String::new(),
            name: node.class_name().to_owned(),
            kind: IssueKind::AnimationsUnavailable { reason },
        })
        .collect();
    Ok(result)
}

fn geometry_field(assembly: &Assembly, node: &EntityNode) -> Option<SourceLocation> {
    let root = assembly.root()?;
    let record_index = root.entity_record_index()?;
    if node.record_index() != Some(record_index)
        || root.guid() != node.guid()
        || assembly.forge_origin() != node.forge_origin.as_deref()
    {
        return None;
    }
    root.geometry_selectors.model_field()
}

#[derive(Default)]
struct Selection {
    names: Vec<String>,
    extra: Vec<String>,
    selectors: Vec<NameSelector>,
    complete: bool,
}

impl Selection {
    fn resolve(
        self,
        models: &ArchiveModels<'_>,
        folders: &[&str],
        owner: Option<&OwnerInputs<'_>>,
    ) -> Result<CreatureClips, ConversionError> {
        let Self {
            names,
            extra,
            selectors,
            complete,
        } = self;
        let (set, sources) = if let Some(owner) = owner {
            let clips = read_named(names, |choice| {
                models.animations_with_clip_evidence(folders, choice, &extra)
            })?;
            let report = owner::report(
                owner,
                &SelectionInputs {
                    names: &selectors,
                    clips: &clips,
                    complete: complete && clips.set().unread.is_empty(),
                },
            )?;
            (clips.into_set(), Some(report))
        } else {
            let set = read_named(names, |choice| {
                models.animation_values(folders, choice, &extra)
            })?;
            (set, None)
        };
        Ok(CreatureClips {
            set,
            sources,
            issues: Vec::new(),
        })
    }
}

fn select(
    models: &ArchiveModels<'_>,
    database: &str,
    params: &ChrParams,
    folders: &[&str],
    mode: EvidenceMode,
    reasons: &mut Vec<String>,
) -> Option<Selection> {
    if params.folders.is_empty() {
        reasons.push("the parameter file of the skeleton names no animation folder".to_owned());
        return None;
    }
    if params.capped {
        reasons.push(format!(
            "the parameter file of the skeleton lists more than {MAX_PARAM_SOURCES} animation folders or track databases, the others are left out"
        ));
    }
    let (
        Clips {
            mut names,
            selectors,
            ..
        },
        database_complete,
    ) = database_names(models, database, mode, reasons)?;
    let extra: Vec<String> = params
        .databases
        .iter()
        .filter_map(|path| models.entry_of(path))
        .collect();
    let files = clip_files::below(models, folders);
    if !files.has_database && extra.is_empty() {
        names.retain(|name| files.stems.contains(&name.to_ascii_lowercase()));
    }
    let complete = database_complete && !params.capped && extra.len() == params.databases.len();
    Some(Selection {
        names,
        extra,
        selectors,
        complete,
    })
}

/// Returns the clip names of `database`, adding to `reasons` what it could not read or had to drop;
/// `None` when the database itself gives none.
fn database_names(
    models: &ArchiveModels<'_>,
    database: &str,
    mode: EvidenceMode,
    reasons: &mut Vec<String>,
) -> Option<(Clips, bool)> {
    match database::clips(models, mode, database) {
        Ok(mut read) => {
            let complete = mode == EvidenceMode::Checked
                && read.unread.is_empty()
                && read.truncated.is_empty()
                && !read.unpositioned_selectors;
            reasons.extend(std::mem::take(&mut read.unread).into_iter().map(|(file, reason)| {
                format!(
                    "the animation database {file}, nested in {database}, cannot be read: {reason}"
                )
            }));
            reasons.append(&mut read.truncated);
            Some((read, complete))
        }
        Err(DatabaseProblem::Missing) => {
            reasons.push(format!(
                "the animation database {database} is not in the Archive"
            ));
            None
        }
        Err(DatabaseProblem::Unreadable(reason)) => {
            reasons.push(format!(
                "the animation database {database} cannot be read: {reason}"
            ));
            None
        }
    }
}

/// Reads the parameter file beside the skeleton of the root geometry `geometry`: the file itself
/// for a skeleton, the one a character definition names otherwise.
fn parameters(
    models: &ArchiveModels<'_>,
    geometry: &str,
    mode: EvidenceMode,
) -> Result<(ChrParams, Option<ParameterRoute>), String> {
    let (skeleton, cdf) = if cdf::is_character_definition(geometry) {
        let (origin, bytes) = files::read(models, geometry, MAX_CDF_BYTES, mode);
        let bytes =
            bytes.map_err(|failure| format!("the character definition {geometry}: {failure}"))?;
        let (skeleton, cdf) = match mode {
            EvidenceMode::Checked => {
                cdf::read_skeleton_with_position(&bytes).map(|(skeleton, field)| {
                    (
                        skeleton,
                        Some(CdfModel {
                            input: origin,
                            field,
                        }),
                    )
                })
            }
            EvidenceMode::ValuesOnly => {
                cdf::read(&bytes).map(|character| (character.skeleton, None))
            }
        }
        .map_err(|reason| format!("the character definition {geometry}: {reason}"))?;
        let skeleton = skeleton
            .ok_or_else(|| format!("the character definition {geometry} names no skeleton"))?;
        (skeleton, cdf)
    } else {
        (geometry.to_owned(), None)
    };
    let path = gear_clip::params_path(&skeleton);
    let (params, bytes) = files::read(models, &path, MAX_CHRPARAMS_BYTES, mode);
    let (parsed, length) = match bytes {
        Ok(bytes) => gear_clip::read_params(&bytes)
            .map(|parsed| (parsed, bytes.len() as u64))
            .map_err(|reason| format!("the parameter file {path} cannot be read: {reason}")),
        Err(ModelFailure::Missing) => {
            Err(format!("the parameter file {path} is not in the Archive"))
        }
        Err(other) => Err(format!("the parameter file {path} cannot be read: {other}")),
    }?;
    Ok((
        parsed,
        (mode == EvidenceMode::Checked).then(|| ParameterRoute {
            skeleton,
            cdf,
            params: params.map(|input| (input, length)),
        }),
    ))
}

/// Retries once without unresolved database names such as blend spaces.
fn read_named<T: Default>(
    names: Vec<String>,
    read: impl Fn(&AnimationChoice) -> Result<T, ConversionError>,
) -> Result<T, ConversionError> {
    if names.is_empty() {
        return Ok(T::default());
    }
    let choice = AnimationChoice::Named(names);
    match read(&choice) {
        Err(ConversionError::UnknownAnimations { names: missing }) => {
            let AnimationChoice::Named(mut present) = choice else {
                return Ok(T::default());
            };
            let missing: HashSet<&str> = missing.iter().map(String::as_str).collect();
            present.retain(|name| !missing.contains(name.as_str()));
            if present.is_empty() {
                return Ok(T::default());
            }
            read(&AnimationChoice::Named(present))
        }
        other => other,
    }
}
