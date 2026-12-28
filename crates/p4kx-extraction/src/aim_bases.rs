// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{
    Animation, AnimationBounds, AnimationChoice, AnimationSet, CancelToken, ConversionError,
    PathIndex, kind, normalised, source_of, under_prefixes,
};
use crate::animation_load::Kind;

impl AnimationSet {
    /// Samples body folders below Data in archive order, alternating CAF and DBA sources.
    ///
    /// The file limit also bounds the number of clips offered in the viewer.
    ///
    /// # Errors
    /// Reports cancellation and invalid source selections.
    pub fn aim_bases(
        index: &PathIndex<'_>,
        folders: &[&str],
        bones: &[p4kx_model::Bone],
        bounds: AnimationBounds,
        cancel: &CancelToken,
    ) -> Result<Vec<Animation>, ConversionError> {
        let prefixes: Vec<_> = folders
            .iter()
            .map(|p| format!("data/{}/", normalised(p).trim_end_matches('/')))
            .collect();
        let mut loose = Vec::new();
        let mut banks = Vec::new();
        for (at, entry) in index.archive().entries().iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(ConversionError::Cancelled);
            }
            let Some(kind) = kind(entry.path()) else {
                continue;
            };
            if !under_prefixes(entry.path(), &prefixes)
                || entry.uncompressed_size() > bounds.bytes
                || index.position(entry.path()) != Some(at)
            {
                continue;
            }
            let group = match kind {
                Kind::Caf => &mut loose,
                Kind::Dba => &mut banks,
            };
            if group.len() < bounds.files {
                group.push(entry);
            }
            if loose.len() == bounds.files && banks.len() == bounds.files {
                break;
            }
        }
        let mut remaining = bounds.bytes;
        let mut sources = Vec::new();
        for i in 0..loose.len().max(banks.len()) {
            for entry in [loose.get(i), banks.get(i)].into_iter().flatten() {
                if sources.len() == bounds.files {
                    break;
                }
                if let Some(left) = remaining.checked_sub(entry.uncompressed_size()) {
                    remaining = left;
                    sources.push(source_of(entry));
                }
            }
        }
        let set = Self::from_sources(index, sources, &AnimationChoice::All, &[], Some(cancel))?;
        Ok(set
            .animations
            .into_iter()
            .filter(|clip| {
                !clip.additive
                    && clip.duration_seconds() > 0.0
                    && clip
                        .track_binding_indices(bones)
                        .iter()
                        .any(Option::is_some)
            })
            .take(bounds.files)
            .collect())
    }
}
