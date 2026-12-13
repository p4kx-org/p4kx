// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::ops::Range;

use p4kx_archive::EntryOrigin;
use p4kx_model::{AnimationClipCoordinates, AnimationHeader};

use crate::animation_listing::ClipEvidence;
use crate::animation_sources::UnreadClipEvidence;
use crate::model_info::ModelBoneOrigins;
use crate::model_info::animation_origin_sites::{self, AnimationChunkSites, clip_site};
use crate::{
    AnimationListing, FieldOrigin, FieldOrigins, FieldPath, InputScope, SourceInput,
    SourceLocation, SourceScope, SourceUse, SourceUseRole, SourceUses, UnreadAnimation,
};

const CLIP_FIELDS: [&str; 9] = [
    "name",
    "path",
    "frames_per_second",
    "end_frame",
    "duration_seconds",
    "additive",
    "tracks",
    "bound_tracks",
    "keys",
];

pub(super) fn write(
    listing: &AnimationListing,
    bones: &ModelBoneOrigins<'_>,
    uses: &SourceUses,
    fields: &mut FieldOrigins,
) -> io::Result<()> {
    let unknown = uses.origin(&[], false);
    let mut path = FieldPath::parse("/animations").map_err(io::Error::other)?;
    fields
        .insert(path.clone(), unknown.clone())
        .map_err(io::Error::other)?;
    let skeleton = if listing
        .animations
        .iter()
        .any(|clip| !clip.controller_ids.is_empty())
    {
        bones.controller_ids_origin().map_err(io::Error::other)?
    } else {
        uses.origin(&[], false)
    };
    for (index, (header, label)) in listing.animations.iter().zip(&listing.origins).enumerate() {
        path.push_index(index).map_err(io::Error::other)?;
        let evidence = listing
            .evidence
            .as_ref()
            .and_then(|evidence| evidence.rows.get(index));
        write_clip(fields, &path, header, label, evidence, &skeleton, uses)?;
        path.pop();
    }
    let mut path = FieldPath::parse("/unread_animations").map_err(io::Error::other)?;
    fields
        .insert(path.clone(), unknown)
        .map_err(io::Error::other)?;
    for (index, row) in listing.unread.iter().enumerate() {
        path.push_index(index).map_err(io::Error::other)?;
        let evidence = listing
            .evidence
            .as_ref()
            .and_then(|evidence| evidence.unread.get(index));
        write_unread(fields, &path, row, evidence, uses)?;
        path.pop();
    }
    Ok(())
}

fn write_clip(
    fields: &mut FieldOrigins,
    path: &FieldPath,
    header: &AnimationHeader,
    label: &str,
    evidence: Option<&ClipEvidence>,
    skeleton: &FieldOrigin,
    uses: &SourceUses,
) -> io::Result<()> {
    let entry = EntrySites::of(evidence.and_then(|clip| clip.entry.as_ref()), label, uses)?;
    let source = entry
        .as_ref()
        .map_or_else(|| uses.origin(&[], false), EntrySites::path);
    put(fields, path, "source", source.clone())?;
    let Some((entry, clip)) = entry.as_ref().zip(evidence) else {
        return write_unknown(fields, path, uses);
    };
    let Some(coords) = clip.coordinates.as_ref() else {
        return write_unknown(fields, path, uses);
    };
    let metadata =
        AnimationChunkSites::of(&entry.scope, coords.metadata_chunk()).map_err(io::Error::other)?;
    let data =
        AnimationChunkSites::of(&entry.scope, coords.data_chunk()).map_err(io::Error::other)?;
    let metadata = ClipSites {
        entry,
        ordinal: clip.ordinal,
        decoded: clip.decoded,
        chunk: coords.metadata_chunk().ordinal(),
        selected: metadata,
    };
    let data = ClipSites {
        entry,
        ordinal: clip.ordinal,
        decoded: clip.decoded,
        chunk: coords.data_chunk().ordinal(),
        selected: data,
    };
    write_metadata(fields, path, &metadata, coords, source)?;
    write_counts(
        fields,
        path,
        &data,
        coords,
        !header.controller_ids.is_empty(),
        skeleton,
    )
}

fn write_unknown(fields: &mut FieldOrigins, path: &FieldPath, uses: &SourceUses) -> io::Result<()> {
    for name in CLIP_FIELDS {
        put(fields, path, name, uses.origin(&[], false))?;
    }
    Ok(())
}

fn write_metadata(
    fields: &mut FieldOrigins,
    path: &FieldPath,
    metadata: &ClipSites<'_>,
    coords: &AnimationClipCoordinates,
    source: FieldOrigin,
) -> io::Result<()> {
    let authored = coords.database_path();
    let name = match authored {
        Some(bytes) => metadata.value("databasePath", bytes, false)?,
        None => source,
    };
    put(fields, path, "name", name.clone())?;
    put(fields, path, "path", name)?;
    let selected = metadata.with_database_count(coords)?;
    for (field, bytes) in [
        ("frames_per_second", coords.frame_rate()),
        ("end_frame", coords.end_frame()),
        ("additive", coords.flags()),
    ] {
        let mut uses = selected.clone();
        uses.push(metadata.see(field, bytes, SourceUseRole::Conversion)?);
        put(fields, path, field, metadata.origin(&uses, true))?;
    }
    let mut timing = animation_origin_sites::authored_timing_sites(
        &metadata.entry.scope,
        metadata.ordinal,
        coords,
        &metadata.selected,
    )
    .map_err(io::Error::other)?;
    timing.extend(selected.into_iter().skip(metadata.selected.selectors.len()));
    put(
        fields,
        path,
        "duration_seconds",
        metadata.origin(&timing, true),
    )
}

fn write_counts(
    fields: &mut FieldOrigins,
    path: &FieldPath,
    data: &ClipSites<'_>,
    coords: &AnimationClipCoordinates,
    has_tracks: bool,
    skeleton: &FieldOrigin,
) -> io::Result<()> {
    let mut uses = animation_origin_sites::controller_count_sites(
        &data.entry.scope,
        data.ordinal,
        coords,
        &data.selected,
    )
    .map_err(io::Error::other)?;
    let direct_block = coords.database_count().is_none();
    let counts = data.origin(&uses, direct_block);
    put(fields, path, "tracks", counts.clone())?;
    put(fields, path, "keys", counts.clone())?;
    let bound = if has_tracks {
        uses.push(data.see(
            "controllerIds",
            coords.controller_ids(),
            SourceUseRole::Conversion,
        )?);
        let sample = data.origin(&uses, direct_block);
        data.entry
            .uses
            .origin_with_origins([&sample, skeleton], true)
            .map_err(io::Error::other)?
    } else {
        counts
    };
    put(fields, path, "bound_tracks", bound)
}

fn write_unread(
    fields: &mut FieldOrigins,
    path: &FieldPath,
    row: &UnreadAnimation,
    evidence: Option<&UnreadClipEvidence>,
    uses: &SourceUses,
) -> io::Result<()> {
    let unknown = uses.origin(&[], false);
    let entry = EntrySites::of(
        evidence.and_then(|row| row.origin.as_ref()),
        &row.source,
        uses,
    )?;
    let source = entry
        .as_ref()
        .map_or_else(|| unknown.clone(), EntrySites::path);
    put(fields, path, "source", source.clone())?;
    let (name, reason) = if let Some((entry, coords)) = entry
        .as_ref()
        .zip(evidence.and_then(|row| row.coordinates.as_ref()))
    {
        let selected = AnimationChunkSites::of(&entry.scope, coords.metadata_chunk())
            .map_err(io::Error::other)?;
        let metadata = ClipSites {
            entry,
            ordinal: coords.ordinal(),
            decoded: false,
            chunk: coords.metadata_chunk().ordinal(),
            selected,
        };
        let name = if let Some(bytes) = coords.database_path() {
            metadata.value("databasePath", bytes, false)?
        } else {
            source
        };
        let reason = match coords.additive_flags() {
            Some(bytes) => {
                let mut uses = metadata.selected.selectors.clone();
                uses.push(metadata.see("additive", bytes, SourceUseRole::Selector)?);
                metadata.origin(&uses, coords.database_path().is_none())
            }
            None => unknown,
        };
        (name, reason)
    } else {
        (unknown.clone(), unknown)
    };
    put(fields, path, "name", name)?;
    put(fields, path, "reason", reason)
}

struct EntrySites<'a> {
    uses: &'a SourceUses,
    scope: SourceScope,
    path: SourceUse,
    complete: bool,
}

impl<'a> EntrySites<'a> {
    fn of(
        entry: Option<&EntryOrigin>,
        label: &str,
        uses: &'a SourceUses,
    ) -> io::Result<Option<Self>> {
        let Some(entry) = entry.filter(|entry| entry.entry().path() == label) else {
            return Ok(None);
        };
        let complete = entry.ancestors().all(|ancestor| ancestor.is_some());
        let scope = uses
            .observe(SourceInput::Archive(entry), InputScope::Payload)
            .map_err(io::Error::other)?;
        let path = scope
            .for_scope(InputScope::ArchiveDirectoryMetadata)
            .at(
                SourceLocation::Metadata {
                    field: "path".into(),
                },
                SourceUseRole::Conversion,
            )
            .map_err(io::Error::other)?;
        Ok(Some(Self {
            uses,
            scope,
            path,
            complete,
        }))
    }

    fn path(&self) -> FieldOrigin {
        self.uses
            .origin(std::slice::from_ref(&self.path), self.complete)
    }
}

struct ClipSites<'a> {
    entry: &'a EntrySites<'a>,
    ordinal: usize,
    decoded: bool,
    chunk: usize,
    selected: AnimationChunkSites,
}

impl ClipSites<'_> {
    fn see(&self, field: &str, bytes: Range<u64>, role: SourceUseRole) -> io::Result<SourceUse> {
        clip_site(
            &self.entry.scope,
            self.ordinal,
            self.chunk,
            field,
            bytes,
            role,
        )
        .map_err(io::Error::other)
    }

    fn value(&self, field: &str, bytes: Range<u64>, complete: bool) -> io::Result<FieldOrigin> {
        let mut uses = self.selected.selectors.clone();
        uses.push(self.see(field, bytes, SourceUseRole::Conversion)?);
        Ok(self.origin(&uses, complete))
    }

    fn with_database_count(&self, coords: &AnimationClipCoordinates) -> io::Result<Vec<SourceUse>> {
        let mut uses = self.selected.selectors.clone();
        if let Some(bytes) = coords.database_count() {
            uses.push(self.see("clipCount", bytes, SourceUseRole::Selector)?);
        }
        Ok(uses)
    }

    fn origin(&self, uses: &[SourceUse], complete: bool) -> FieldOrigin {
        self.entry.uses.origin(
            uses,
            complete && !self.decoded && self.selected.complete && self.entry.complete,
        )
    }
}

fn put(
    fields: &mut FieldOrigins,
    path: &FieldPath,
    name: &str,
    origin: FieldOrigin,
) -> io::Result<()> {
    let mut path = path.clone();
    path.push_field(name).map_err(io::Error::other)?;
    fields.insert(path, origin).map_err(io::Error::other)
}

#[cfg(test)]
#[path = "model_animation_listing_origin_tests.rs"]
mod tests;
