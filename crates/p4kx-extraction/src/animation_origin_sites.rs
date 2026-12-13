// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Original animation coordinates shared by extraction reports.

use std::ops::Range;

use p4kx_model::{
    AnimationChunkCoordinates, AnimationClipCoordinates, AnimationFrameChannel, ModelBoneSources,
};

use crate::{SourceEvidenceError, SourceLocation, SourceScope, SourceUse, SourceUseRole};

/// Original chunk selectors for one decoded animation input.
#[non_exhaustive]
pub struct AnimationChunkSites {
    /// Header and chunk table selectors.
    pub selectors: Vec<SourceUse>,
    /// Whether the original table row and type prefix were observed.
    pub complete: bool,
}

impl AnimationChunkSites {
    /// Observes the header and table selectors that identify this chunk.
    ///
    /// # Errors
    /// Returns an error if a selector position cannot be represented.
    pub fn of(
        scope: &SourceScope,
        chunk: &AnimationChunkCoordinates,
    ) -> Result<Self, SourceEvidenceError> {
        let mut selectors = Vec::new();
        for (field, start, end) in [
            ("signature", 0, 4),
            ("rowCount", 8, 12),
            ("tableOffset", 12, 16),
        ] {
            selectors.push(site(
                scope,
                "cryEngineChunkHeader",
                field,
                vec![start, end],
                SourceUseRole::Selector,
            )?);
        }
        if let Some(prefix) = chunk.type_prefix() {
            let first = prefix.first_word();
            selectors.push(site(
                scope,
                "cryEngineChunkTable",
                "animationTypePrefix",
                vec![
                    first.start,
                    first.end,
                    prefix.stride(),
                    prefix.count() as u64,
                ],
                SourceUseRole::Selector,
            )?);
        }
        if let Some(row) = chunk.row() {
            for (field, bytes) in [
                ("type", &row.kind),
                ("version", &row.version),
                ("offset", &row.offset),
            ] {
                selectors.push(site(
                    scope,
                    "cryEngineChunkTable",
                    field,
                    vec![chunk.ordinal() as u64, bytes.start, bytes.end],
                    SourceUseRole::Selector,
                )?);
            }
        }
        Ok(Self {
            selectors,
            complete: chunk.row().is_some() && chunk.type_prefix().is_some(),
        })
    }
}

/// Observes one field of the original selected clip.
///
/// # Errors
/// Returns an error if the original position cannot be represented.
pub fn clip_site(
    scope: &SourceScope,
    clip: usize,
    chunk: usize,
    field: &str,
    bytes: Range<u64>,
    role: SourceUseRole,
) -> Result<SourceUse, SourceEvidenceError> {
    site(
        scope,
        "cryEngineAnimation",
        field,
        vec![clip as u64, chunk as u64, bytes.start, bytes.end],
        role,
    )
}

fn frame_site(
    scope: &SourceScope,
    clip: usize,
    chunk: usize,
    controller: usize,
    channel: &str,
    bytes: Range<u64>,
) -> Result<SourceUse, SourceEvidenceError> {
    site(
        scope,
        "cryEngineAnimationFrame",
        channel,
        vec![
            clip as u64,
            chunk as u64,
            controller as u64,
            bytes.start,
            bytes.end,
        ],
        SourceUseRole::Conversion,
    )
}

/// Exact original uses involved in the decoded duration calculation.
#[non_exhaustive]
pub struct AnimationDurationSites {
    /// Timing words and the winning key when it extends the authored duration.
    pub uses: Vec<SourceUse>,
    /// Whether the relevant selectors were observed.
    pub complete: bool,
}

/// Observes the original timing inputs of one decoded clip.
///
/// # Errors
/// Returns an error if an original position cannot be represented.
pub fn duration_sites(
    scope: &SourceScope,
    ordinal: usize,
    coords: &AnimationClipCoordinates,
    authored_end: u32,
    metadata: &AnimationChunkSites,
    data: &AnimationChunkSites,
) -> Result<AnimationDurationSites, SourceEvidenceError> {
    let mut uses = authored_timing_sites(scope, ordinal, coords, metadata)?;
    let mut complete = metadata.complete;
    if let Some(last) = coords
        .last_frame()
        .filter(|frame| u32::from(frame.frame()) > authored_end)
    {
        uses.extend_from_slice(&data.selectors);
        let channel = match last.channel() {
            AnimationFrameChannel::Rotation => "rotation",
            AnimationFrameChannel::Translation => "translation",
            _ => {
                return Ok(AnimationDurationSites {
                    uses,
                    complete: false,
                });
            }
        };
        let chunk = coords.data_chunk().ordinal();
        uses.push(frame_site(
            scope,
            ordinal,
            chunk,
            last.controller(),
            channel,
            last.bytes(),
        )?);
        uses.push(clip_site(
            scope,
            ordinal,
            chunk,
            "frameChannelDescriptor",
            last.descriptor(),
            SourceUseRole::Selector,
        )?);
        complete &= data.complete;
    }
    Ok(AnimationDurationSites { uses, complete })
}

pub(super) fn authored_timing_sites(
    scope: &SourceScope,
    ordinal: usize,
    coords: &AnimationClipCoordinates,
    metadata: &AnimationChunkSites,
) -> Result<Vec<SourceUse>, SourceEvidenceError> {
    let chunk = coords.metadata_chunk().ordinal();
    let mut uses = metadata.selectors.clone();
    for (field, bytes) in [
        ("frames_per_second", coords.frame_rate()),
        ("end_frame", coords.end_frame()),
    ] {
        uses.push(clip_site(
            scope,
            ordinal,
            chunk,
            field,
            bytes,
            SourceUseRole::Conversion,
        )?);
    }
    Ok(uses)
}

/// Observes original block and descriptor selectors used by animation counts.
///
/// # Errors
/// Returns an error if an original position cannot be represented.
pub fn controller_count_sites(
    scope: &SourceScope,
    ordinal: usize,
    coords: &AnimationClipCoordinates,
    selection: &AnimationChunkSites,
) -> Result<Vec<SourceUse>, SourceEvidenceError> {
    let chunk = coords.data_chunk().ordinal();
    let block = coords.controller_block();
    let ids = coords.controller_ids();
    let mut uses = selection.selectors.clone();
    uses.push(clip_site(
        scope,
        ordinal,
        chunk,
        "controllerBlockHeader",
        block.start..ids.start,
        SourceUseRole::Selector,
    )?);
    let descriptors = ids.end..block.end;
    if !descriptors.is_empty() {
        uses.push(clip_site(
            scope,
            ordinal,
            chunk,
            "controllerDescriptors",
            descriptors,
            SourceUseRole::Conversion,
        )?);
    }
    Ok(uses)
}

/// Observes the strided controller ID words if all selected bones have physical positions.
///
/// # Errors
/// Returns an error if the original descriptor cannot be represented.
pub fn skeleton_controller_ids_site(
    scope: &SourceScope,
    skeleton: &ModelBoneSources,
    count: usize,
) -> Result<Option<SourceUse>, SourceEvidenceError> {
    controller_words(skeleton, count)
        .map(|words| {
            site(
                scope,
                "cryEngineSkeleton",
                "controllerIds",
                words,
                SourceUseRole::Conversion,
            )
        })
        .transpose()
}

fn controller_words(skeleton: &ModelBoneSources, count: usize) -> Option<Vec<u64>> {
    let first = skeleton.bone(0)?.controller_id();
    let stride = if count == 1 {
        first.end - first.start
    } else {
        skeleton
            .bone(1)?
            .controller_id()
            .start
            .checked_sub(first.start)?
    };
    for ordinal in 0..count {
        let shift = stride.checked_mul(ordinal as u64)?;
        let range = skeleton.bone(ordinal)?.controller_id();
        if range != (first.start.checked_add(shift)?..first.end.checked_add(shift)?) {
            return None;
        }
    }
    Some(vec![
        skeleton.chunk() as u64,
        first.start,
        first.end,
        stride,
        count as u64,
    ])
}

fn site(
    scope: &SourceScope,
    namespace: &str,
    field: &str,
    indices: Vec<u64>,
    role: SourceUseRole,
) -> Result<SourceUse, SourceEvidenceError> {
    scope.at(
        SourceLocation::Subresource {
            namespace: namespace.into(),
            field: field.into(),
            indices,
        },
        role,
    )
}
