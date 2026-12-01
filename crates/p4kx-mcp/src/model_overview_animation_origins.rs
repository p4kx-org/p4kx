// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model_info::animation_origin_sites::{AnimationChunkSites, clip_site};
use p4kx_extraction::{
    ArchiveModelAnimationSummary, FieldOrigins, FieldPath, InputScope, PositionedUnreadAnimation,
    SourceEncryption, SourceEvidenceError, SourceInput, SourceLocation, SourceUse, SourceUseRole,
};

use crate::content_origin::EntryPageSources;
use crate::model_animation_navigation::Navigation;
use crate::model_item_page::{self, EvidenceError};

pub(super) fn write(
    summary: &ArchiveModelAnimationSummary,
    model: &EntryPageSources,
    fields: &mut FieldOrigins,
    witness_only: bool,
) -> Result<(), EvidenceError> {
    let path = FieldPath::parse("/structuredContent/counts")?;
    let navigation = if witness_only {
        Navigation::witness(&summary.admissions)
    } else {
        Navigation::Complete(&summary.admissions)
    };
    let observed = navigation.origin(model)?;
    // Decoded admission also depends on key readability.
    let clips = model.uses.origin_with_origins([&observed], false)?;
    model_item_page::put(fields, &path, "animations", clips)?;
    let mut uses = vec![model.leaf_path()?];
    if witness_only {
        let encrypted = summary.unread.iter().find(|row| {
            row.coordinates()
                .is_some_and(|coords| coords.additive_flags().is_some())
                && row
                    .origin()
                    .is_some_and(|origin| origin.encryption() == SourceEncryption::Encrypted)
        });
        if let Some(row) = encrypted.or_else(|| summary.unread.first()) {
            record_unread(model, row, &mut uses)?;
        }
    } else {
        for row in &summary.unread {
            record_unread(model, row, &mut uses)?;
        }
    }
    model_item_page::put(
        fields,
        &path,
        "unread_animations",
        model.origin_when(&uses, false),
    )
}

fn record_unread(
    model: &EntryPageSources,
    row: &PositionedUnreadAnimation,
    uses: &mut Vec<SourceUse>,
) -> Result<(), SourceEvidenceError> {
    let Some(origin) = row.origin() else {
        return Ok(());
    };
    let source = SourceInput::Archive(origin);
    if let Some((coords, flags)) = row
        .coordinates()
        .and_then(|coords| Some((coords, coords.additive_flags()?)))
    {
        let scope = model.uses.observe(source, InputScope::Payload)?;
        let chunk = coords.metadata_chunk();
        uses.extend(AnimationChunkSites::of(&scope, chunk)?.selectors);
        uses.push(clip_site(
            &scope,
            coords.ordinal(),
            chunk.ordinal(),
            "additive",
            flags,
            SourceUseRole::Selector,
        )?);
    } else {
        let scope = model
            .uses
            .observe(source, InputScope::ArchiveDirectoryMetadata)?;
        uses.push(scope.at(
            SourceLocation::Metadata {
                field: "path".into(),
            },
            SourceUseRole::Selector,
        )?);
    }
    Ok(())
}
