// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Explicit opt-in for values without field origins or dependency assessments.

use p4kx_extraction::{
    Archive, Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::{CatalogRecordCoverage, DatasetAvailability, ParsedCatalogQueries};
use crate::CatalogError;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_query_session::{self, CatalogQuerySource};
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::texts::TextSources;

#[path = "client_profile_values.rs"]
mod client_profile_values;
pub use client_profile_values::ClientProfileValues;

/// A borrowed Archive view that skips optional evidence on each read.
#[must_use]
pub struct ArchiveValuesOnly<'archive> {
    pub(super) archive: &'archive Archive,
}

impl<'archive> ArchiveValuesOnly<'archive> {
    /// Borrows an Archive without changing the evidence policy of other readers.
    pub const fn new(archive: &'archive Archive) -> Self {
        Self { archive }
    }
}

/// A borrowed query view that skips optional evidence for each call.
///
/// Results cannot establish complete dependencies or unencrypted inputs.
#[must_use]
pub struct ValuesOnly<'query, 'session> {
    pub(in crate::build) parsed: &'query ParsedCatalogQueries<'session>,
}

impl<'session> ParsedCatalogQueries<'session> {
    /// Borrows a values-only view without changing other reads on this session.
    pub const fn values_only(&self) -> ValuesOnly<'_, 'session> {
        ValuesOnly { parsed: self }
    }
}

/// Record selection diagnostics independent of any assessment of projected fields.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ValueSelection {
    /// Physical indices whose headers could not be classified.
    pub unreadable_headers: Vec<u32>,
    /// Selected physical indices with unreadable bodies.
    pub unreadable_bodies: Vec<u32>,
    /// Development leftovers excluded by catalog policy.
    pub skipped_leftovers: usize,
}

impl ValueSelection {
    pub(super) fn physical(selection: CatalogRecordCoverage) -> Self {
        Self {
            unreadable_headers: selection.unreadable_headers,
            unreadable_bodies: selection.unreadable_bodies,
            skipped_leftovers: selection.skipped_leftovers,
        }
    }
}

/// Owned records and physical selection diagnostics without field assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct OwnedRecordValues<Row> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the Record family in the schema.
    pub availability: DatasetAvailability,
    /// Matching rows in the same order as the checked query.
    pub rows: Vec<Row>,
    /// Unreadable records and excluded leftovers.
    pub selection: ValueSelection,
    /// Source and dependency checks skipped for this query.
    pub evidence: EvidenceStatus,
}

/// Selected physical records and their local texts without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct RecordValues<'source, Row> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the Record family in the schema.
    pub availability: DatasetAvailability,
    /// Matching rows in the same order as the checked query.
    pub rows: Vec<Row>,
    /// Public names reached by the selected records.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Game texts reached by the selected records.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages for a localized family.
    pub requested_languages: Vec<Language>,
    /// Selected languages with available files.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the selected translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection failures, independent of dependency coverage.
    pub selection: ValueSelection,
    /// Source and dependency checks skipped for this query.
    pub evidence: EvidenceStatus,
}

pub(super) struct Batch<'source, Row, Dependencies = ()> {
    pub(super) table: CatalogTable<Row>,
    pub(super) public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    pub(super) game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    pub(super) requested_languages: Vec<Language>,
    pub(super) available_languages: Vec<Language>,
    pub(super) localization_notes: Vec<LocalizationNote>,
    pub(super) coverage: CatalogRecordCoverage,
    pub(super) dependencies: Dependencies,
}

impl<'source, Row, Dependencies> Batch<'source, Row, Dependencies> {
    pub(super) const fn unlocalized(
        table: CatalogTable<Row>,
        coverage: CatalogRecordCoverage,
        dependencies: Dependencies,
    ) -> Self {
        Self {
            table,
            public_names: Vec::new(),
            game_texts: Vec::new(),
            requested_languages: Vec::new(),
            available_languages: Vec::new(),
            localization_notes: Vec::new(),
            coverage,
            dependencies,
        }
    }

    pub(super) fn values<Output>(
        self,
        archive: &Archive,
        cancel: Option<&CancelToken>,
        rows: impl FnOnce(Vec<Row>) -> Vec<Output>,
    ) -> Result<RecordValues<'source, Output>, CatalogError> {
        let rows = rows(self.table.rows);
        catalog_query_session::checkpoint(cancel)?;
        Ok(RecordValues {
            build: archive.build().cloned(),
            availability: self.table.availability,
            rows,
            public_names: self.public_names,
            game_texts: self.game_texts,
            requested_languages: self.requested_languages,
            available_languages: self.available_languages,
            localization_notes: self.localization_notes,
            selection: ValueSelection::physical(self.coverage),
            evidence: EvidenceStatus::Unassessed,
        })
    }
}

pub(in crate::build) fn origins(
    mode: EvidenceMode,
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    sources: &TextSources,
) -> Result<CatalogOrigins, CatalogError> {
    match mode {
        EvidenceMode::Checked => entry.with_texts(archive, sources),
        EvidenceMode::ValuesOnly => {
            CatalogOrigins::for_text_values(archive, entry.entry(), sources)
        }
    }
}

impl<'source, Row> RecordValues<'source, Row> {
    /// Resolves a public name among the texts referenced by these records.
    #[must_use]
    pub fn public_name(
        &self,
        reference: &PublicNameRef,
    ) -> Option<&CanonicalText<'source, PublicNameRef>> {
        public_name(&self.public_names, reference)
    }

    /// Resolves a protected text among the texts referenced by these records.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        game_text(&self.game_texts, reference)
    }
}

pub(super) fn public_name<'read, 'source>(
    rows: &'read [CanonicalText<'source, PublicNameRef>],
    reference: &PublicNameRef,
) -> Option<&'read CanonicalText<'source, PublicNameRef>> {
    rows.iter().find(|text| {
        text.id
            .value()
            .is_some_and(|id| id.as_str() == reference.as_str())
    })
}

pub(super) fn game_text<'read, 'source>(
    rows: &'read [CanonicalText<'source, GameTextRef>],
    reference: &GameTextRef,
) -> Option<&'read CanonicalText<'source, GameTextRef>> {
    rows.iter().find(|text| text.id.value() == Some(reference))
}
