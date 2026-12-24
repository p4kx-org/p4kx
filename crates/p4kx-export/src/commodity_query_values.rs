// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::read::Query;
use super::{CommodityDefinition, CommodityPresentation};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ValueSelection, ValuesOnly, values_only,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};

/// Selected commodities with their presentations and texts without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct CommodityValues<'source> {
    /// Originating Archive Build when identified.
    pub build: Option<Build>,
    /// Presence of the commodity family in the schema.
    pub availability: DatasetAvailability,
    /// Physical commodities and admitted resource fallbacks in canonical order.
    pub definitions: Vec<CommodityDefinition<'source>>,
    /// Presentations in matching definition order.
    pub presentations: Vec<CommodityPresentation>,
    /// Referenced public names.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Referenced protected texts.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages including unavailable payloads.
    pub requested_languages: Vec<Language>,
    /// Languages read for this selection.
    pub available_languages: Vec<Language>,
    /// Diagnostics from the localization payloads read.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection failures and skipped leftovers.
    pub selection: ValueSelection,
    /// Selected Entity indices omitted because their resource binding could not be read.
    pub projection_failures: Vec<u32>,
    /// Source and dependency checks skipped by this query.
    pub evidence: EvidenceStatus,
}

impl<'source> CommodityValues<'source> {
    /// Resolves a public name within this result.
    #[must_use]
    pub fn public_name(
        &self,
        reference: &PublicNameRef,
    ) -> Option<&CanonicalText<'source, PublicNameRef>> {
        values_only::public_name(&self.public_names, reference)
    }

    /// Resolves a protected text within this result.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies commodity definitions, resource fallbacks and corresponding presentations.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_commodities<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(CommodityValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                selection,
                requested_languages: self.parsed.languages(),
                cancel,
            };
            query.project(
                EvidenceMode::ValuesOnly,
                |batch, presentations, projection_failures, _| {
                    checkpoint(cancel)?;
                    Ok(inspect(CommodityValues {
                        build: archive.build().cloned(),
                        availability: batch.table.availability,
                        definitions: batch.table.rows,
                        presentations,
                        public_names: batch.public_names,
                        game_texts: batch.game_texts,
                        requested_languages: batch.requested_languages,
                        available_languages: batch.available_languages,
                        localization_notes: batch.localization_notes,
                        selection: ValueSelection::physical(batch.coverage),
                        projection_failures,
                        evidence: EvidenceStatus::Unassessed,
                    }))
                },
            )
        })
    }
}
