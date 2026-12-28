// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::PathBuf;

use anyhow::Result;
use p4kx_extraction::model::{LodSelection, MaterialReading, ModelError, PositionBox};
use p4kx_extraction::{
    AimSelectionError, AnimationChoice, AnimationListing, AnimationSet, ConversionError, GltfError,
    ModelSource, PathIndex, TextureVerdicts,
};

use crate::cli_model::{ModelAction, ModelArgs, ModelFileSource};
use crate::cli_provenance::ProvenanceArg;
use crate::model_glb;
use crate::model_info::info;

/// Runs `p4kx model info` or `p4kx model glb`.
pub(crate) fn run(args: &ModelArgs, as_json: bool, mode: ProvenanceArg) -> Result<()> {
    match &args.action {
        ModelAction::Info(source) => info(
            &open_listing(source, as_json && mode != ProvenanceArg::ValuesOnly, mode)?,
            as_json,
            mode,
        ),
        action @ ModelAction::Glb { .. } => {
            mode.checked()?;
            model_glb::run(action, as_json)
        }
    }
}

/// Reads the animations `choice` selects for the model Entry `entry` of the Archive `index` is
/// over; none without a choice.
pub(crate) fn archive_animations(
    index: &PathIndex<'_>,
    entry: &str,
    source: &ModelFileSource,
    choice: Option<&AnimationChoice>,
) -> Result<AnimationSet> {
    Ok(choice
        .map(|choice| AnimationSet::from_archive(index, entry, choice, &source.animation_sources))
        .transpose()?
        .unwrap_or_default())
}

/// Reads the animations `choice` selects for the model file `source` names; none without a
/// choice.
pub(crate) fn disk_animations(
    source: &ModelFileSource,
    choice: Option<&AnimationChoice>,
) -> Result<AnimationSet> {
    let extra: Vec<PathBuf> = source.animation_sources.iter().map(PathBuf::from).collect();
    Ok(choice
        .map(|choice| AnimationSet::from_disk(&source.path, choice, &extra))
        .transpose()?
        .unwrap_or_default())
}

/// Opens the model `source` names and lists its animations from their headers.
fn open_listing(
    source: &ModelFileSource,
    with_origins: bool,
    mode: ProvenanceArg,
) -> Result<(ModelSource, AnimationListing)> {
    if let Some(entry) = &source.entry {
        let archive = crate::key::open(&source.path)?;
        let index = PathIndex::new(&archive);
        let verdicts = TextureVerdicts::new();
        let model = if with_origins {
            ModelSource::from_index_with_listing_provenance(
                &index,
                entry,
                &verdicts,
                mode.checked()?,
            )?
        } else {
            ModelSource::from_index_reading(
                &index,
                entry,
                LodSelection::All,
                PositionBox::default(),
                MaterialReading::Plain,
                &verdicts,
            )?
        };
        let listing = if with_origins {
            AnimationListing::from_archive_with_origins(&index, entry, &source.animation_sources)?
        } else {
            AnimationListing::from_archive(&index, entry, &source.animation_sources)?
        };
        return Ok((model, listing));
    }
    let model = if with_origins {
        ModelSource::from_file_with_material_provenance(&source.path, mode.checked()?)?
    } else {
        ModelSource::from_file_reading(&source.path, LodSelection::All, MaterialReading::Plain)?
    };
    let extra: Vec<PathBuf> = source.animation_sources.iter().map(PathBuf::from).collect();
    let listing = AnimationListing::from_disk(&source.path, &extra)?;
    Ok((model, listing))
}

/// Returns whether `error` is a model failure caused by the command line: a geometry companion
/// that does not exist or a LOD the model does not have.
pub(crate) fn is_invalid_input(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<AimSelectionError>(),
        Some(
            AimSelectionError::Angles
                | AimSelectionError::Missing(_)
                | AimSelectionError::Ambiguous
                | AimSelectionError::Selection
                | AimSelectionError::Motion(
                    p4kx_extraction::model::AimError::Base
                        | p4kx_extraction::model::AimError::Target
                        | p4kx_extraction::model::AimError::Rig
                        | p4kx_extraction::model::AimError::Limit
                )
        )
    ) || matches!(
        error.downcast_ref::<ConversionError>(),
        Some(
            ConversionError::Model {
                source: ModelError::MissingGeometry { .. } | ModelError::NoSuchLod { .. },
                ..
            } | ConversionError::UnknownAnimations { .. }
                | ConversionError::NotAnimationFile { .. }
                | ConversionError::Glb {
                    source: GltfError::NoSuchLod { .. },
                    ..
                }
        )
    )
}

/// Returns whether `error` is a model failure caused by an unreadable or corrupt model or
/// companion.
pub(crate) fn is_archive_error(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<ConversionError>(),
        Some(
            ConversionError::Model {
                source: ModelError::Companion { .. }
                    | ModelError::CompanionChunks { .. }
                    | ModelError::NoMesh { .. }
                    | ModelError::Corrupt { .. },
                ..
            } | ConversionError::Animation { .. }
        )
    )
}
