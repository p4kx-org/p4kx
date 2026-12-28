// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::SourceUseRole;
use p4kx_extraction::chunks::{ChunkFile, ivo};
use p4kx_extraction::model::{AnimationError, AnimationSource};

use super::image_projection;
use super::origin::{self as proof, AnimationOrigins};
use super::payload::{self as wire, AnimationPayload, Entry, EntryLayout, Family};
use super::skeleton_selection::{self, SelectedSkeleton};
use crate::origin_contributions::OriginContributions;
use crate::{
    Capability, FieldGroup, MediaError, MediaIssue, MediaKind, MediaWriter, Projection, Provider,
    Severity, SourceContext, Status, Subresource, required_reader,
};

pub(crate) struct AnimationProvider;

#[cfg(test)]
#[path = "provider_observation_tests.rs"]
mod observation_tests;

impl Provider for AnimationProvider {
    fn capability(&self) -> Capability {
        let mut capability = Capability::new(
            MediaKind::Animation,
            "p4kx.animation.source",
            "1.13.0",
            "Exact animation and image Entry bytes with positioned source data and separate decoded sample chunks.",
        );
        capability.field_groups = vec![
            FieldGroup::new(
                "chunk-table",
                "Every original chunk type, version and source extent.",
            ),
            FieldGroup::new(
                "aim-clips",
                "Compact loose AIM metadata and decoded controller samples.",
            ),
            FieldGroup::new(
                "caf-and-dba-clips",
                "Metadata records, complete flags, original DBA name positions, controller encoding words, frames and decoded keys in authored order.",
            ),
            FieldGroup::new(
                "recoverable-dba-metadata",
                "Physical DBA records and names that do not have a readable controller block.",
            ),
            FieldGroup::new_with_unsupported_projection(
                "aim-pose-semantics",
                "AIM controller samples retain their stored values without directional pose synthesis.",
            ),
            FieldGroup::new(
                "animation-images",
                "Global animation image chunks, CAF records, and directional paths, polar grid and pose-block ranges.",
            ),
            FieldGroup::new_with_unsupported_projection(
                "directional-image-pose-semantics",
                "Directional pose data remains recoverable from the opaque range of each record.",
            ),
            FieldGroup::new(
                "entity-clip-catalogue",
                "Optional root Entity scope with positioned rig declarations, exact DBA alias candidates, explicit lookup outcomes and physical clips.",
            ),
            FieldGroup::new(
                "skeleton-binding",
                "Optional exact Entry in the owning Archive; original controller and bone selections are supplementary.",
            ),
        ];
        capability
    }

    fn directory_complete(
        &self,
        context: &mut crate::DirectoryContext<'_, '_, '_>,
        writer: &mut MediaWriter<'_>,
    ) -> Result<(), MediaError> {
        super::entity_catalogue::emit(context.lookup, writer)
    }

    fn source(
        &self,
        context: &SourceContext<'_>,
        writer: &mut MediaWriter<'_>,
    ) -> Result<Projection, MediaError> {
        project_with(context, writer, required_reader::read_all)
    }
}

pub(super) fn project_with<B: AsRef<[u8]>>(
    context: &SourceContext<'_>,
    writer: &mut MediaWriter<'_>,
    read: impl FnOnce(&SourceContext<'_>, &MediaWriter<'_>) -> Result<B, MediaError>,
) -> Result<Projection, MediaError> {
    let name = context.entry.path();
    let Some(family) = Family::of(name) else {
        return Ok(Projection::Skipped);
    };
    let input = context.origin_input(writer)?;
    let origins = AnimationOrigins {
        input: &input,
        entry: context.entry.index(),
    };
    let bytes = read(context, writer)?;
    let contents = bytes.as_ref();
    let size = contents.len() as u64;
    if size != context.source.size {
        return Err(MediaError::Contract(
            "animation payload length differs from the verified source".into(),
        ));
    }
    let file = match ChunkFile::parse(contents) {
        Ok(file) => file,
        Err(error) => {
            entry(family, None, Some(&error), size, &origins, writer)?;
            return Ok(Projection::Written);
        }
    };
    super::projection::table(&file, &origins, writer)?;
    if matches!(family, Family::Aim) && !recognized_aim(&file) {
        entry(family, Some(&file), None, size, &origins, writer)?;
        return Ok(Projection::Written);
    }
    let skeleton = match family {
        Family::Caf | Family::Dba | Family::Aim => skeleton_selection::selected(context, writer)?,
        Family::CafImage | Family::DirectionalBlendImage => None,
    };
    if let Some(skeleton) = skeleton {
        skeleton.write(&origins, writer)?;
    }
    let skeleton = skeleton.and_then(skeleton_selection::SkeletonSelection::parsed);
    let image_issue = image_projection::write(&file, family, context, &origins, writer)?;
    let clip_issue = clips(name, family, &file, &origins, skeleton, writer)?;
    let issue = match (&image_issue, &clip_issue) {
        (Some(cause), _) => Some(cause as &dyn Error),
        (None, Some(cause)) => Some(cause as &dyn Error),
        (None, None) => None,
    };
    entry(family, Some(&file), issue, size, &origins, writer)?;
    Ok(Projection::Written)
}

fn clips(
    name: &str,
    family: Family,
    file: &ChunkFile<&[u8]>,
    origins: &AnimationOrigins<'_>,
    skeleton: Option<&SelectedSkeleton>,
    writer: &mut MediaWriter<'_>,
) -> Result<Option<AnimationError>, MediaError> {
    let source = match family {
        Family::CafImage | Family::DirectionalBlendImage => return Ok(None),
        Family::Caf => AnimationSource::read_caf(name, file),
        Family::Aim => AnimationSource::read_aim(name, file),
        Family::Dba => return super::dba_projection::clips(name, file, origins, skeleton, writer),
    };
    match source {
        Ok(clip) => {
            super::projection::clip(file, clip, origins, skeleton, writer)?;
            Ok(None)
        }
        Err(error) => Ok(Some(error)),
    }
}

fn recognized_aim(file: &ChunkFile<&[u8]>) -> bool {
    file.chunks_of(ivo::SKELETON).next().is_some() || file.chunks_of(ivo::BSHAPES).next().is_some()
}

fn entry(
    family: Family,
    file: Option<&ChunkFile<&[u8]>>,
    failure: Option<&dyn Error>,
    size: u64,
    origins: &AnimationOrigins<'_>,
    writer: &mut MediaWriter<'_>,
) -> Result<(), MediaError> {
    let mut prepared = origins.prepared()?;
    let extension = origins.extension(writer)?;
    proof::at(
        &mut prepared,
        "/data/payload/family",
        extension.clone(),
        writer,
    )?;
    let mut issues = Vec::new();
    let status = if let Some(error) = failure {
        issues.push(structure_issue(
            error,
            size,
            origins,
            &mut prepared,
            writer,
        )?);
        Status::Partial
    } else {
        Status::Complete
    };
    let chunk_count = file.map(|file| file.chunks().len());
    let layout = match (file, family) {
        (None, _) => EntryLayout::InvalidContainer,
        (Some(file), Family::Aim) if !recognized_aim(file) => EntryLayout::OpaqueAim,
        (Some(_), Family::CafImage | Family::DirectionalBlendImage) => EntryLayout::ImageIndex,
        (Some(_), _) => EntryLayout::ClipInventory,
    };
    let layout_source = layout_origin(file, family, &extension, origins, writer)?;
    proof::at(&mut prepared, "/data/payload/layout", layout_source, writer)?;
    let count = if chunk_count.is_some() {
        origins.payload(8..12, "chunkCount", SourceUseRole::Payload, writer)?
    } else {
        origins.unknown()
    };
    proof::at(&mut prepared, "/data/payload/chunk_count", count, writer)?;
    prepared.write(
        writer,
        &Subresource::new(wire::ENTRY, Vec::new()),
        status,
        &AnimationPayload::Entry(Entry {
            family,
            layout,
            chunk_count,
        }),
        &issues,
    )
}

fn layout_origin(
    file: Option<&ChunkFile<&[u8]>>,
    family: Family,
    extension: &OriginContributions,
    origins: &AnimationOrigins<'_>,
    writer: &MediaWriter<'_>,
) -> Result<OriginContributions, MediaError> {
    let Some(file) = file else {
        return Ok(origins.unknown());
    };
    let mut layout = writer.capture_origins();
    layout.include_original(extension)?;
    layout.include_original(&origins.payload(
        0..4,
        "containerSignature",
        SourceUseRole::Selector,
        writer,
    )?)?;
    if matches!(family, Family::Aim) && !file.chunks().is_empty() {
        layout.include_original(&origins.payload(
            file.table_range(),
            "chunkExtentTable",
            SourceUseRole::Selector,
            writer,
        )?)?;
    }
    Ok(layout.finish())
}

fn structure_issue(
    error: &dyn Error,
    size: u64,
    origins: &AnimationOrigins<'_>,
    prepared: &mut crate::origin_prepared::PreparedRecordOrigins,
    writer: &MediaWriter<'_>,
) -> Result<MediaIssue, MediaError> {
    let evidence = origins.payload(0..size, "animationParse", SourceUseRole::Conversion, writer)?;
    proof::at(prepared, "/issues", evidence, writer)?;
    let detail = error
        .source()
        .map_or_else(|| error.to_string(), |cause| format!("{error}: {cause}"));
    Ok(MediaIssue::new(
        "animation.structure",
        "entry",
        Severity::Warning,
        detail,
    ))
}
