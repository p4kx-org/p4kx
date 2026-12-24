// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::open_entry;
use super::{ArchiveAnimationAdmission, PositionedUnreadAnimation, read_model};
use crate::animation_select::ReadEvidence;
use crate::animation_set::{folder_entries, source_of};
use crate::{ConversionError, PathIndex, UnreadAnimation, animation_select};

/// Decoded model animation counts and the original metadata examined for their selection.
#[derive(Debug)]
#[non_exhaustive]
pub struct ArchiveModelAnimationSummary {
    /// The number of readable clips admitted to the model.
    pub clips: usize,
    /// The rows rejected while reading or selecting the clips.
    pub unread: Vec<PositionedUnreadAnimation>,
    /// Original admission observations from the same read.
    pub admissions: Vec<ArchiveAnimationAdmission>,
}

impl ArchiveModelAnimationSummary {
    /// Counts decoded clips and returns unread rows without recording admission evidence.
    ///
    /// # Errors
    /// As [`crate::AnimationSet::from_archive`] for [`crate::AnimationChoice::All`].
    pub fn read_values(
        index: &PathIndex<'_>,
        model_entry: &str,
    ) -> Result<(usize, Vec<UnreadAnimation>), ConversionError> {
        let sources = folder_entries(index, model_entry)
            .into_iter()
            .map(source_of)
            .collect();
        animation_select::summarize(sources, |label| open_entry(index, label, None, None))
    }

    /// Counts the original decoded clip and unread selections without retaining decoded tracks.
    ///
    /// # Errors
    /// As [`crate::AnimationSet::from_archive`] for [`crate::AnimationChoice::All`].
    pub fn read(index: &PathIndex<'_>, model_entry: &str) -> Result<Self, ConversionError> {
        let mut admissions = Vec::new();
        let gathered = read_model(
            index,
            model_entry,
            ReadEvidence::Counts,
            |origin, loaded| {
                admissions.extend(ArchiveAnimationAdmission::retained(origin, loaded));
            },
        )?;
        Ok(Self {
            clips: gathered.animations.len(),
            unread: gathered.unread,
            admissions,
        })
    }
}
