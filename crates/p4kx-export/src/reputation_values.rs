// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::super::{ValueSelection, ValuesOnly, values_only};
use super::{
    DatasetAvailability, FactionReputationDefinition, ReputationContextDefinition,
    ReputationPerkList, ReputationRows, ReputationSelection, SandboxTriggerRecordDefinition,
    ScopeDefinition, StandingDefinition,
};
use crate::CatalogError;
use crate::catalog_query_session::checkpoint;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::source_value_catalog::SourceRecordReference;

/// One requested reputation family with physical selection diagnostics.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ReputationValueRows<Row> {
    /// Presence of the original family in the schema.
    pub availability: DatasetAvailability,
    /// Definitions in canonical GUID and physical Record order.
    pub rows: Vec<Row>,
    /// Unreadable and excluded records in the requested selection.
    pub selection: ValueSelection,
    /// Origin and dependency checks skipped by this query.
    pub evidence: EvidenceStatus,
}

impl<Row> ReputationRows<Row> {
    fn values(self) -> ReputationValueRows<Row> {
        ReputationValueRows {
            availability: self.availability,
            rows: self.rows,
            selection: ValueSelection::physical(self.coverage),
            evidence: EvidenceStatus::Unassessed,
        }
    }
}

/// Selected reputation definitions and texts without field origins or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ReputationValues<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// The faction reputation definitions, when requested.
    pub faction_reputations: Option<ReputationValueRows<FactionReputationDefinition<'source>>>,
    /// The scope definitions, when requested.
    pub scopes: Option<ReputationValueRows<ScopeDefinition<'source>>>,
    /// The standing definitions, when requested.
    pub standings: Option<ReputationValueRows<StandingDefinition<'source>>>,
    /// The authored reputation display contexts, when requested.
    pub contexts: Option<ReputationValueRows<ReputationContextDefinition<'source>>>,
    /// The authored reputation perk lists, when requested.
    pub perks: Option<ReputationValueRows<ReputationPerkList<'source>>>,
    /// The standalone manual trigger Records, when requested.
    pub trigger_records: Option<ReputationValueRows<SandboxTriggerRecordDefinition<'source>>>,
    /// Canonical public-name entries referenced by the result.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Canonical protected text entries referenced by the result.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales including those absent from the Archive.
    pub requested_languages: Vec<Language>,
    /// Requested locales whose payloads were available and read.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the localization payloads read by the query.
    pub localization_notes: Vec<LocalizationNote>,
    /// Origin and dependency checks skipped by this query.
    pub evidence: EvidenceStatus,
}

impl<'source> ReputationValues<'source> {
    /// Resolves a protected text among entries referenced by this result.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }

    /// Resolves a compatible standing link from this Archive among the selected standings.
    #[must_use]
    pub fn standing(
        &self,
        link: &SourceRecordReference<'_>,
    ) -> Option<&StandingDefinition<'source>> {
        super::standing(&self.standings.as_ref()?.rows, link)
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies the selected reputation families without field origins or dependency assessment.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_reputation<T>(
        &self,
        selection: ReputationSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ReputationValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed
            .project_reputation(selection, cancel, EvidenceMode::ValuesOnly, |batch, _| {
                checkpoint(cancel)?;
                Ok(inspect(ReputationValues {
                    build: batch.build,
                    faction_reputations: batch.rows.faction_reputations.map(ReputationRows::values),
                    scopes: batch.rows.scopes.map(ReputationRows::values),
                    standings: batch.rows.standings.map(ReputationRows::values),
                    contexts: batch.rows.contexts.map(ReputationRows::values),
                    perks: batch.rows.perks.map(ReputationRows::values),
                    trigger_records: batch.rows.trigger_records.map(ReputationRows::values),
                    public_names: batch.public_names,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    evidence: EvidenceStatus::Unassessed,
                }))
            })
    }
}
