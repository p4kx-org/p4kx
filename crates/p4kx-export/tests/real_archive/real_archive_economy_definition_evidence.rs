// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::path::Path;

use p4kx_export::catalog_queries::commodities::CommoditySnapshot;
use p4kx_export::catalog_queries::{CatalogRecordCoverage, DatasetAvailability};
use p4kx_extraction::{Archive, Build, DataForgeEntry, Language, SourceInventory};
use serde::Serialize;

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, GuidHeaders, StreamedDefinitionDigests, TestResult, require_marker_inventory,
    wire_row,
};
use crate::real_archive_verification::print_line;

use super::{COUNT, FAMILIES, Family};

pub(super) struct Census([Expected; COUNT]);

struct Expected {
    rows: usize,
    skipped: usize,
}

impl Census {
    pub(super) fn parse(config: &str) -> TestResult<Self> {
        let expected = config
            .split(',')
            .map(|slot| {
                let (rows, skipped) = slot.split_once(':').ok_or("expected rows:skipped")?;
                Ok(Expected {
                    rows: rows.parse()?,
                    skipped: skipped.parse()?,
                })
            })
            .collect::<TestResult<Vec<_>>>()?;
        Ok(Self(
            expected
                .try_into()
                .map_err(|_| "expected seven route counts")?,
        ))
    }

    fn get(&self, family: Family) -> TestResult<&Expected> {
        self.0
            .get(family as usize)
            .ok_or_else(|| "missing installed route census".into())
    }
}

pub(super) struct RecordScope<'read> {
    pub(super) build: Option<&'read Build>,
    pub(super) availability: DatasetAvailability,
    pub(super) inventory: &'read SourceInventory,
    pub(super) coverage: &'read CatalogRecordCoverage,
}

pub(super) struct Evidence<'archive, 'directory> {
    archive: &'archive Archive,
    expected: Census,
    retained: Option<RetainedEconomy<'archive, 'directory>>,
}

struct RetainedEconomy<'source, 'directory> {
    tables: StreamedDefinitionDigests<'directory, COUNT>,
    headers: GuidHeaders<'source>,
}

impl<'archive, 'directory> Evidence<'archive, 'directory> {
    pub(super) const fn cold(archive: &'archive Archive, expected: Census) -> Self {
        Self {
            archive,
            expected,
            retained: None,
        }
    }

    pub(super) fn retained(
        archive: &'archive Archive,
        expected: Census,
        directory: &'directory Path,
        entry: &'archive DataForgeEntry,
    ) -> TestResult<Self> {
        Ok(Self {
            retained: Some(RetainedEconomy {
                tables: StreamedDefinitionDigests::new(
                    directory,
                    FAMILIES.map(|family| match family {
                        Family::CommodityPresentation => DefinitionOwner::CommodityPresentation,
                        _ => DefinitionOwner::Record,
                    }),
                ),
                headers: GuidHeaders::new(entry)?,
            }),
            ..Self::cold(archive, expected)
        })
    }

    pub(super) fn records<Row: Serialize>(
        &mut self,
        family: Family,
        scope: &RecordScope<'_>,
        rows: &[Row],
        index: impl Fn(&Row) -> Option<u32>,
    ) -> TestResult {
        let mut seen = HashSet::new();
        for row in rows {
            let index = index(row).ok_or("a typed row lacks its physical Record index")?;
            if !seen.insert(index) {
                return Err(format!("{} repeats a physical Record index", family.path()).into());
            }
        }
        self.check_scope(family, scope, rows.len())?;
        if let Some(retained) = &mut self.retained {
            retained
                .tables
                .retain(family as usize, scope.availability, rows, scope.inventory)?;
        }
        Ok(())
    }

    pub(super) fn presentation(
        &mut self,
        scope: &RecordScope<'_>,
        snapshot: &CommoditySnapshot<'_>,
    ) -> TestResult {
        let family = Family::CommodityPresentation;
        let slot = family as usize;
        self.check_scope(family, scope, snapshot.presentations.len())?;
        if snapshot.definitions.len() != snapshot.presentations.len() {
            return Err("a Commodity definition or presentation lacks its paired row".into());
        }
        if let Some(retained) = &mut self.retained {
            retained
                .tables
                .record_availability(slot, scope.availability)?;
            retained.tables.prepare_marker_table(slot)?;
        }
        let mut record_indices = HashSet::new();
        for (definition, presentation) in snapshot.definitions.iter().zip(&snapshot.presentations) {
            let header = definition.source();
            let original = header.guid();
            let projected = presentation.commodity_guid();
            let record = *header
                .record_index()
                .value()
                .ok_or("the Commodity owner is not physical")?;
            let guid = *original
                .value()
                .ok_or("the Commodity definition lacks its original GUID")?;
            if projected.value().map(|value| value.get()) != Some(guid)
                || original.origin() != projected.origin()
                || !projected.origin().source_uses_refs().is_empty()
                || !record_indices.insert(record)
            {
                return Err("the Commodity definition and presentation disagree on the physical owner or marker".into());
            }
            if let Some(retained) = &mut self.retained {
                let reference = retained.headers.reference(record, guid)?;
                retained.tables.retain_addressed_marker_row(
                    slot,
                    wire_row(presentation)?,
                    reference.as_str(),
                )?;
            }
        }
        Ok(())
    }

    fn check_scope(&self, family: Family, scope: &RecordScope<'_>, count: usize) -> TestResult {
        let path = family.path();
        require_marker_inventory(scope.inventory)?;
        let expected = self.expected.get(family)?;
        let uses = scope.inventory.use_count();
        let sources = scope.inventory.source_count();
        require_readable(path, scope.coverage)?;
        if scope.build.is_none()
            || scope.build != self.archive.build()
            || !known(scope.availability, count)
            || count != expected.rows
            || scope.coverage.skipped_leftovers != expected.skipped
        {
            return Err(format!(
                "{path}: expected matching Build, {} rows, {} skipped, observed {count} {:?}, skipped={} uses={uses} sources={sources}",
                expected.rows, expected.skipped, scope.availability, scope.coverage.skipped_leftovers,
            ).into());
        }
        print_line(&format!(
            "Economy definition SDK: dataset={path} availability={:?} rows={count} inventoryUses={uses} inventorySources={sources} skippedLeftovers={}",
            scope.availability, scope.coverage.skipped_leftovers,
        ));
        Ok(())
    }

    pub(super) fn texts(
        &mut self,
        public: &[impl Serialize],
        protected: &[impl Serialize],
        inventory: &SourceInventory,
        requested: &[Language],
        available: &[Language],
    ) -> TestResult {
        if available
            .iter()
            .any(|language| !requested.contains(language))
            || (!public.is_empty() || !protected.is_empty()) && requested.is_empty()
        {
            return Err("the localized economy query has inconsistent language scope".into());
        }
        require_marker_inventory(inventory)?;
        if let Some(retained) = &mut self.retained {
            retained.tables.retain_marker_texts(public, protected)?;
        }
        Ok(())
    }

    pub(super) fn finish(self) -> TestResult<StreamedDefinitionDigests<'directory, COUNT>> {
        let retained = self
            .retained
            .ok_or("the retained economy proof was not captured")?;
        let mut tables = retained.tables;
        tables.retain_independent_header_inventory(&retained.headers.inventory()?)?;
        Ok(tables)
    }
}

pub(super) fn require_readable(path: &str, coverage: &CatalogRecordCoverage) -> TestResult {
    if !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
    {
        return Err(format!(
            "{path}: unreadableHeaders={} unreadableBodies={} incompleteFields={}",
            coverage.unreadable_headers.len(),
            coverage.unreadable_bodies.len(),
            coverage.incomplete_fields.len(),
        )
        .into());
    }
    Ok(())
}

const fn known(availability: DatasetAvailability, count: usize) -> bool {
    matches!(
        (availability, count),
        (DatasetAvailability::Available, _) | (DatasetAvailability::Absent, 0)
    )
}
