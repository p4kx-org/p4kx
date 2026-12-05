// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{ArchiveAnimationAdmission, PositionedUnreadAnimation, read_model};
use crate::animation_select::ReadEvidence;
use crate::{ConversionError, PathIndex};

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
