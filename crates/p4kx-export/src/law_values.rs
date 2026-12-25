// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::{
    InfractionDefinition, InfractionSetDefinition, JurisdictionDefinition, LawFamily, LawRows,
    SecurityNetworkManifest, source,
};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};

/// A requested law family with unassessed origins, including empty selections.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LawValueRows<Row> {
    /// Presence of the original family in the schema.
    pub availability: DatasetAvailability,
    /// Definitions in canonical GUID and physical Record order.
    pub rows: Vec<Row>,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

impl<Row> LawRows<Row> {
    fn into_values(self) -> LawValueRows<Row> {
        LawValueRows {
            availability: self.availability,
            rows: self.rows,
            evidence: EvidenceStatus::Unassessed,
        }
    }
}

/// Selected law definitions and their referenced texts without field assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LawValues<'source> {
    /// The installed Archive build, when available.
    pub build: Option<Build>,
    /// Infraction definitions when requested.
    pub infractions: Option<LawValueRows<InfractionDefinition<'source>>>,
    /// Infraction sets when requested.
    pub infraction_sets: Option<LawValueRows<InfractionSetDefinition<'source>>>,
    /// Jurisdictions when requested.
    pub jurisdictions: Option<LawValueRows<JurisdictionDefinition<'source>>>,
    /// Security network manifests when requested.
    pub security_network_manifests: Option<LawValueRows<SecurityNetworkManifest<'source>>>,
    /// Public names referenced by the selected definitions.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts referenced by the selected definitions.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Session languages including unavailable locales.
    pub requested_languages: Vec<Language>,
    /// Requested languages read for the selected records.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the consulted localization payloads.
    pub localization_notes: Vec<LocalizationNote>,
    /// Unreadable records and excluded leftovers across the selection.
    pub selection: ValueSelection,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies law definitions and selected texts without field origins or dependency assessment.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_law<T>(
        &self,
        family: LawFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LawValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        source::query(
            self.parsed,
            family,
            selection.into(),
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, _| {
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(LawValues {
                    build: batch.build,
                    infractions: batch.infractions.map(LawRows::into_values),
                    infraction_sets: batch.infraction_sets.map(LawRows::into_values),
                    jurisdictions: batch.jurisdictions.map(LawRows::into_values),
                    security_network_manifests: batch
                        .security_network_manifests
                        .map(LawRows::into_values),
                    public_names: batch.public_names,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    selection: ValueSelection::physical(batch.coverage),
                    evidence: EvidenceStatus::Unassessed,
                }))
            },
        )
    }
}
