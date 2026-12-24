// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
    SourceUses,
};

use super::EquipmentSnapshot;
use super::read::Query;
use super::rows::Projector;
use crate::CatalogError;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session::{self, CatalogQuerySource};
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::texts::TextSources;

/// Selected physical equipment records and their local texts without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct EquipmentValues<'source, Row> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the equipment family in the schema.
    pub availability: DatasetAvailability,
    /// Matching rows in the same order as the checked query.
    pub rows: Vec<Row>,
    /// Public names reached by the selected equipment records.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Game texts reached by the selected equipment records.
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
    pub(super) fn checked(
        self,
        archive: &Archive,
        uses: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<EquipmentSnapshot<'source, Row, Dependencies>, CatalogError> {
        let source_inventory = uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
        catalog_query_session::checkpoint(cancel)?;
        Ok(EquipmentSnapshot {
            build: archive.build().cloned(),
            availability: self.table.availability,
            rows: self.table.rows,
            public_names: self.public_names,
            game_texts: self.game_texts,
            requested_languages: self.requested_languages,
            available_languages: self.available_languages,
            localization_notes: self.localization_notes,
            source_inventory,
            coverage: self.coverage,
            dependency_coverage: self.dependencies,
        })
    }

    pub(super) fn values<Output>(
        self,
        archive: &Archive,
        cancel: Option<&CancelToken>,
        rows: impl FnOnce(Vec<Row>) -> Vec<Output>,
    ) -> Result<EquipmentValues<'source, Output>, CatalogError> {
        let rows = rows(self.table.rows);
        catalog_query_session::checkpoint(cancel)?;
        Ok(EquipmentValues {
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

pub(super) fn origins(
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

pub(super) fn project<P: Projector, T>(
    values: &ValuesOnly<'_, '_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    finish: impl for<'source> FnOnce(
        Batch<'source, P::Row<'source>>,
        &Archive,
    ) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    let parsed = values.parsed;
    parsed.project(cancel, |archive, entry, forge| {
        Query {
            archive,
            entry,
            forge,
            selection,
            languages: parsed.languages(),
            cancel,
        }
        .project::<P, T>(EvidenceMode::ValuesOnly, None, None, |batch, _| {
            finish(batch, archive)
        })
    })
}
