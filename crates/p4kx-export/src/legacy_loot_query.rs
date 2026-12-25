// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, Record, RecordTree, SourceInventory,
};

use super::read;
use crate::CatalogError;
use crate::Kind;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::values_only::Batch;
use crate::catalog_queries::{
    CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, RecordValues, ValuesOnly,
};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_table::CatalogTable;
use crate::contract_loot_legacy::{LegacyLootArchetype, LegacyLootTable};
use crate::guid_text::CatalogGuid;
use crate::loot_legacy;

/// Scoped original legacy loot rows, physical inputs and coverage.
#[derive(Debug)]
#[non_exhaustive]
pub struct LegacyLootSnapshot<Row> {
    /// Archive Build, when identified.
    pub build: Option<Build>,
    /// Availability of the exact source family.
    pub availability: DatasetAvailability,
    /// Selected rows in Catalog order.
    pub rows: Vec<Row>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Outcomes of the selected original Records.
    pub coverage: CatalogRecordCoverage,
}

impl CatalogQuerySession<'_> {
    /// Queries original older loot tables from the reusable session.
    ///
    /// # Errors
    /// Returns input, origin, change or cancellation errors.
    pub fn with_legacy_loot_tables<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LegacyLootSnapshot<LegacyLootTable<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_legacy_loot_tables(selection, cancel, inspect)
    }

    /// Queries original older loot archetypes from the reusable session.
    ///
    /// # Errors
    /// Returns input, origin, change or cancellation errors.
    pub fn with_legacy_loot_archetypes<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LegacyLootSnapshot<LegacyLootArchetype<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_legacy_loot_archetypes(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Queries older table Records by physical Record index, GUID or family.
    ///
    /// # Errors
    /// Returns input, origin, change or cancellation errors.
    pub fn with_legacy_loot_tables<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LegacyLootSnapshot<LegacyLootTable<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            query.run(selection, &tables()).map(inspect)
        })
    }

    /// Queries older archetype Records by physical Record index, GUID or family.
    ///
    /// # Errors
    /// Returns input, origin, change or cancellation errors.
    pub fn with_legacy_loot_archetypes<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LegacyLootSnapshot<LegacyLootArchetype<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            query.run(selection, &archetypes()).map(inspect)
        })
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies legacy Loot tables and their original physical declarations.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn with_legacy_loot_tables<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, LegacyLootTable<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            query.values(selection, &tables()).map(inspect)
        })
    }

    /// Supplies legacy Loot archetypes and their primary and secondary groups.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn with_legacy_loot_archetypes<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, LegacyLootArchetype<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            query.values(selection, &archetypes()).map(inspect)
        })
    }
}

struct Query<'read, 'source> {
    archive: &'read Archive,
    entry: CatalogQuerySource<'read>,
    forge: &'source DataForge<'source>,
    cancel: Option<&'read CancelToken>,
}

type Project<'source, Row> = fn(
    &Record<'source>,
    &RecordTree<'source>,
    &OriginalCatalogInput<'_, 'source>,
    Option<&CancelToken>,
) -> Result<Row, CatalogError>;

struct LegacyFamily<'source, Row> {
    kind: Kind,
    project: Project<'source, Row>,
    incomplete: fn(&Row) -> bool,
}

fn tables<'source>() -> LegacyFamily<'source, LegacyLootTable<'source>> {
    LegacyFamily {
        kind: Kind::LegacyLootTables,
        project: loot_legacy::legacy_table,
        incomplete: |row| row.original.incomplete_fields,
    }
}

fn archetypes<'source>() -> LegacyFamily<'source, LegacyLootArchetype<'source>> {
    LegacyFamily {
        kind: Kind::LegacyLootArchetypes,
        project: loot_legacy::legacy_archetype,
        incomplete: |row| row.original.incomplete_fields,
    }
}

impl<'source> Query<'_, 'source> {
    fn run<Row>(
        &self,
        selection: CatalogRecordSelection,
        family: &LegacyFamily<'source, Row>,
    ) -> Result<LegacyLootSnapshot<Row>, CatalogError> {
        let origins = self.entry.records(self.archive)?;
        let input = OriginalCatalogInput::new(self.forge, &origins);
        let batch = self.project(selection, family, &input)?;
        let source_inventory = origins.uses.finish_with(|| checkpoint(self.cancel))?;
        checkpoint(self.cancel)?;
        Ok(LegacyLootSnapshot {
            build: self.archive.build().cloned(),
            availability: batch.table.availability,
            rows: batch.table.rows,
            source_inventory,
            coverage: batch.coverage,
        })
    }

    fn values<Row>(
        &self,
        selection: CatalogRecordSelection,
        family: &LegacyFamily<'source, Row>,
    ) -> Result<RecordValues<'source, Row>, CatalogError> {
        let origins = self.entry.record_values(self.archive)?;
        let input = OriginalCatalogInput::new(self.forge, &origins);
        self.project(selection, family, &input)?.values(
            self.archive,
            self.cancel,
            std::convert::identity,
        )
    }

    fn project<Row>(
        &self,
        selection: CatalogRecordSelection,
        family: &LegacyFamily<'source, Row>,
        input: &OriginalCatalogInput<'_, 'source>,
    ) -> Result<Batch<'source, Row>, CatalogError> {
        let mut rows = Vec::new();
        let coverage = read::visit(
            self.forge,
            family.kind,
            selection,
            self.cancel,
            |owner, coverage| {
                let value = (family.project)(&owner.record, &owner.tree, input, self.cancel)?;
                let index = owner.record.index();
                if input.collects_evidence() && (family.incomplete)(&value) {
                    coverage.incomplete_fields.push(index);
                }
                rows.push(((CatalogGuid(owner.record.guid()).text(), index), value));
                Ok(())
            },
        )?;
        rows.sort_unstable_by_key(|(key, _)| *key);
        Ok(Batch {
            table: CatalogTable::new(
                self.forge,
                &[family.kind.records().type_name],
                rows.into_iter().map(|(_, row)| row).collect(),
            ),
            public_names: Vec::new(),
            game_texts: Vec::new(),
            requested_languages: Vec::new(),
            available_languages: Vec::new(),
            localization_notes: Vec::new(),
            coverage,
            dependencies: (),
        })
    }
}
