// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

/// Physical CAF and DBA headers independent of rendering choices.
#[path = "animation_catalogue_headers.rs"]
pub mod headers;

use std::path::{Path, PathBuf};

use p4kx_archive::EntryOrigin;
use p4kx_model::{AnimationClipCoordinates, AnimationHeader};

use crate::animation_load::{ListedClip, load_listed, load_listed_with_positions};
use crate::animation_select::{Gathered, ReadEvidence, read, read_observing};
use crate::animation_set::{folder_entries, source_of};
use crate::animation_sources::UnreadClipEvidence;
use crate::animation_sources::{disk_sources, open_entry, with_extras};
use crate::{
    AnimationChoice, ChunkSource, ConversionError, PathIndex, PositionedUnreadAnimation,
    UnreadAnimation,
};

/// The animations found for a model, described by their headers: names, durations, frame rates,
/// the additive flag, tracks and key counts, with no key decoded.
///
/// It finds the files [`crate::AnimationSet::from_archive`] reads for [`AnimationChoice::All`] and
/// lists the same additive animations as unread; it does not notice a key format the reader
/// does not know.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct AnimationListing {
    /// The animations, ordered by source and then as in the source.
    pub animations: Vec<AnimationHeader>,
    /// The Entry path or file each of `animations` was read from, in step with it.
    pub origins: Vec<String>,
    /// The files and animations that could not be read, and the additive ones.
    pub unread: Vec<UnreadAnimation>,
    /// The number of animation files read.
    pub files: usize,
    pub(crate) evidence: Option<ListingEvidence>,
}

#[derive(Debug, Clone)]
pub(crate) struct ListingEvidence {
    pub(crate) rows: Vec<ClipEvidence>,
    pub(crate) unread: Vec<UnreadClipEvidence>,
}

#[derive(Debug, Clone)]
pub(crate) struct ClipEvidence {
    pub(crate) entry: Option<EntryOrigin>,
    pub(crate) ordinal: usize,
    pub(crate) decoded: bool,
    pub(crate) coordinates: Option<AnimationClipCoordinates>,
}

impl PartialEq for AnimationListing {
    fn eq(&self, other: &Self) -> bool {
        self.animations == other.animations
            && self.origins == other.origins
            && self.unread == other.unread
            && self.files == other.files
    }
}

impl From<Gathered<AnimationHeader>> for AnimationListing {
    fn from(gathered: Gathered<AnimationHeader>) -> Self {
        Self {
            animations: gathered.animations,
            origins: gathered.origins,
            unread: gathered
                .unread
                .into_iter()
                .map(PositionedUnreadAnimation::into_unread)
                .collect(),
            files: gathered.files,
            evidence: None,
        }
    }
}

impl AnimationListing {
    /// Lists the animations of the `.caf` and `.dba` Entries in the folder of the model Entry
    /// `model_entry`, in the folder at the same place below `Data\Animations` and the Entries
    /// `extra`, all looked up through `index`.
    ///
    /// # Errors
    ///
    /// As [`crate::AnimationSet::from_archive`] for [`AnimationChoice::All`].
    pub fn from_archive(
        index: &PathIndex<'_>,
        model_entry: &str,
        extra: &[String],
    ) -> Result<Self, ConversionError> {
        let choice = AnimationChoice::All;
        let sources = archive_sources(index, model_entry, extra, &choice)?;
        read(
            sources,
            &choice,
            |label| open_entry(index, label, None, None),
            load_listed,
        )
        .map(Self::from)
    }

    /// Lists archive animations with original Entry and clip positions.
    ///
    /// # Errors
    /// As [`Self::from_archive`].
    pub fn from_archive_with_origins(
        index: &PathIndex<'_>,
        model_entry: &str,
        extra: &[String],
    ) -> Result<Self, ConversionError> {
        let choice = AnimationChoice::All;
        let sources = archive_sources(index, model_entry, extra, &choice)?;
        let gathered = read_observing(
            sources,
            &choice,
            |label, failed| open_entry(index, label, None, Some(failed)),
            load_listed_with_positions,
            ReadEvidence::SelectedAndUnread,
            |_, _| {},
        )?;
        Ok(Self::with_evidence(gathered))
    }

    fn with_evidence(gathered: Gathered<ListedClip>) -> Self {
        let (animations, rows) = gathered
            .animations
            .into_iter()
            .zip(gathered.archive_sources)
            .map(|(row, entry)| {
                let (header, ordinal, coordinates) = row.header.into_parts();
                (
                    header,
                    ClipEvidence {
                        entry,
                        ordinal,
                        decoded: row.decoded,
                        coordinates,
                    },
                )
            })
            .unzip();
        let (unread, unread_evidence) = gathered
            .unread
            .into_iter()
            .map(PositionedUnreadAnimation::into_parts)
            .unzip();
        Self {
            animations,
            origins: gathered.origins,
            unread,
            files: gathered.files,
            evidence: Some(ListingEvidence {
                rows,
                unread: unread_evidence,
            }),
        }
    }

    /// Lists the animations of the `.caf` and `.dba` files in the folder of the model file `model`
    /// and the files `extra`.
    ///
    /// # Errors
    ///
    /// As [`crate::AnimationSet::from_disk`] for [`AnimationChoice::All`].
    pub fn from_disk(model: &Path, extra: &[PathBuf]) -> Result<Self, ConversionError> {
        let choice = AnimationChoice::All;
        let sources = disk_sources(model, &choice, extra)?;
        read(
            sources,
            &choice,
            |label| ChunkSource::from_file(Path::new(label)),
            load_listed,
        )
        .map(Self::from)
    }
}

fn archive_sources(
    index: &PathIndex<'_>,
    model_entry: &str,
    extra: &[String],
    choice: &AnimationChoice,
) -> Result<Vec<crate::animation_set::Source>, ConversionError> {
    let sources = folder_entries(index, model_entry)
        .into_iter()
        .map(source_of)
        .collect();
    with_extras(index, sources, choice, extra)
}
