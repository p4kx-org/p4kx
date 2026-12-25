// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::{Query, StarmapDefinitionRows, StarmapDefinitionSelection};
use crate::CatalogError;
use crate::catalog_queries::{
    CanonicalText, CatalogRecordCoverage, DatasetAvailability, GameTextRef, PublicNameRef,
    ValuesOnly,
};
use crate::catalog_query_session::checkpoint;

/// Localized starmap definitions without field origins or dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct StarmapDefinitionValues<'source> {
    /// Archive Build, when known.
    pub build: Option<Build>,
    /// Presence of the selected definition family.
    pub availability: DatasetAvailability,
    /// Selected rows in canonical order.
    pub rows: StarmapDefinitionRows<'source>,
    /// Public names referenced by the selection.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts referenced by the selection.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Languages requested by this session.
    pub requested_languages: Vec<Language>,
    /// Requested languages read for this selection.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the selected locales.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection diagnostics and observed field issues.
    pub selection: CatalogRecordCoverage,
    /// Field origins and dependencies remain unassessed.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies authored starmap definitions and selected texts without optional assessments.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn with_starmap_definitions<T>(
        &self,
        selection: StarmapDefinitionSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(StarmapDefinitionValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let requested_languages = self.parsed.languages();
            Query {
                selection,
                requested_languages,
                cancel,
            }
            .read(
                archive,
                entry,
                forge,
                EvidenceMode::ValuesOnly,
                |batch, _| {
                    checkpoint(cancel)?;
                    Ok(inspect(StarmapDefinitionValues {
                        build: archive.build().cloned(),
                        availability: batch.availability,
                        rows: batch.rows,
                        public_names: batch.public_names,
                        game_texts: batch.game_texts,
                        requested_languages: requested_languages.to_vec(),
                        available_languages: batch.available_languages,
                        localization_notes: batch.localization_notes,
                        selection: batch.coverage,
                        evidence: EvidenceStatus::Unassessed,
                    }))
                },
            )
        })
    }
}
