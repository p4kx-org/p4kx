// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, CancelToken, DataForge, EvidenceMode, EvidenceStatus, Record, RecordTree,
    SourceInventory, TreeBuilder,
};

#[path = "catalog_record_plan.rs"]
pub(super) mod plan;

use super::values_only::{Batch, OwnedRecordValues, ValueSelection};
use super::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::entity_selection::{self, Selected};
use crate::guid_text::{CatalogGuid, sort_by_guid};
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::{CatalogError, Kind};

pub(super) struct RecordRows<Row> {
    pub(super) rows: Vec<Row>,
    pub(super) availability: DatasetAvailability,
    pub(super) source_inventory: SourceInventory,
    pub(super) coverage: CatalogRecordCoverage,
}

/// Projects one original DataForge family with the ordinary Catalog selection policy.
pub(super) fn read<Row>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    kind: Kind,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mut project: impl for<'source> FnMut(
        &RecordTree<'source>,
        &OriginalCatalogInput<'source, 'source>,
        &RecordObservation<'_, 'source>,
    ) -> Result<(Row, Vec<FieldError>), CatalogError>,
) -> Result<RecordRows<Row>, CatalogError> {
    let origins = entry.records(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let mut coverage = CatalogRecordCoverage::default();
    let mut trees = TreeBuilder::new();
    let mut rows = Vec::new();
    selection.for_each(forge, cancel, |record| {
        if !selected(record, kind, &mut coverage) {
            return Ok(());
        }
        checkpoint(cancel)?;
        let Ok(tree) = trees.build(record) else {
            coverage.unreadable_bodies.push(record.index());
            return Ok(());
        };
        let admission = RecordObservation::capture(&input, record)?;
        let (row, notes) = project(&tree, &input, &admission)?;
        if notes
            .iter()
            .any(|note| note.description().issue.blocks_projection())
        {
            coverage.incomplete_fields.push(record.index());
        }
        rows.push(RowWithIdentity {
            guid: CatalogGuid(tree.guid()),
            row,
        });
        Ok(())
    })?;
    sort_by_guid(&mut rows, |row| row.guid);
    let table = CatalogTable::new(
        forge,
        &[kind.records().type_name],
        rows.into_iter().map(|row| row.row).collect(),
    );
    Ok(RecordRows {
        rows: table.rows,
        availability: table.availability,
        source_inventory: origins.uses.finish_with(|| checkpoint(cancel))?,
        coverage,
    })
}

/// Projects owned rows one Record tree at a time without retaining a source inventory.
pub(super) fn read_values<'source, Row>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &'source DataForge<'source>,
    kind: Kind,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mut read: impl FnMut(
        &RecordTree<'source>,
        &OriginalCatalogInput<'_, 'source>,
        &RecordObservation<'_, 'source>,
    ) -> Result<Row, CatalogError>,
) -> Result<OwnedRecordValues<Row>, CatalogError> {
    let origins = entry.record_values(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let plan = plan::OrderedOwnerPlan::select(forge, selection, cancel, |record, coverage| {
        selected(record, kind, coverage)
    })?;
    let (rows, coverage) = plan.project(cancel, |owner, _| {
        let admission = RecordObservation::project(&input, &owner.record)?;
        read(&owner.tree, &input, &admission)
    })?;
    let table = CatalogTable::new(forge, &[kind.records().type_name], rows);
    checkpoint(cancel)?;
    Ok(OwnedRecordValues {
        build: archive.build().cloned(),
        availability: table.availability,
        rows: table.rows,
        selection: ValueSelection::physical(coverage),
        evidence: EvidenceStatus::Unassessed,
    })
}

struct RowWithIdentity<Row> {
    guid: CatalogGuid,
    row: Row,
}

pub(super) fn selected(
    record: &Record<'_>,
    kind: Kind,
    coverage: &mut CatalogRecordCoverage,
) -> bool {
    let classified = if kind == Kind::Items {
        entity_selection::select_item_observed(record, |_, _| {})
    } else {
        record.type_name().and_then(|source_type| {
            if source_type == kind.records().type_name {
                if kind == Kind::BlueprintPools {
                    crate::crafting::ledger::pool_record(record)
                } else {
                    entity_selection::select(record, None)
                }
            } else {
                Ok(None)
            }
        })
    };
    match classified {
        Err(_) => coverage.unreadable_headers.push(record.index()),
        Ok(Some(Selected::Leftover(actual))) if actual == kind => coverage.skipped_leftovers += 1,
        Ok(Some(Selected::Entity(actual))) if actual == kind => return true,
        Ok(_) => {}
    }
    false
}

impl<'source> plan::Owner<'source> {
    pub(super) fn project<Row>(
        &self,
        input: &OriginalCatalogInput<'_, 'source>,
        coverage: &mut CatalogRecordCoverage,
        read: impl FnOnce(
            &RecordTree<'source>,
            &RecordObservation<'_, 'source>,
        ) -> Result<(Row, Vec<FieldError>), CatalogError>,
    ) -> Result<Row, CatalogError> {
        let admission = RecordObservation::project(input, &self.record)?;
        let (row, notes) = read(&self.tree, &admission)?;
        if input.origins().uses.evidence_mode() == EvidenceMode::Checked
            && notes
                .iter()
                .any(|note| note.description().issue.blocks_projection())
        {
            coverage.incomplete_fields.push(self.record.index());
        }
        Ok(row)
    }
}

impl<'source> plan::Plan<'source> {
    pub(super) fn project<Prepared, Row>(
        self,
        forge: &'source DataForge<'source>,
        origins: &CatalogOrigins,
        cancel: Option<&CancelToken>,
        mut read: impl FnMut(
            &RecordTree<'source>,
            &OriginalCatalogInput<'_, 'source>,
            &RecordObservation<'_, 'source>,
            Option<&CancelToken>,
        ) -> Result<(Prepared, Vec<FieldError>), CatalogError>,
        table: impl FnOnce(&DataForge<'_>, Vec<Prepared>) -> CatalogTable<Row>,
    ) -> Result<Batch<'source, Row>, CatalogError> {
        let input = OriginalCatalogInput::new(forge, origins);
        let mut coverage = self.coverage;
        let mut rows = Vec::with_capacity(self.owners.len());
        for owner in self.owners {
            checkpoint(cancel)?;
            let row = owner.project(&input, &mut coverage, |tree, admission| {
                read(tree, &input, admission, cancel)
            })?;
            rows.push(row);
        }
        Ok(Batch::unlocalized(table(forge, rows), coverage, ()))
    }
}

macro_rules! record_family {
    ($method:ident, $snapshot:ident, $row:ident, $project:path) => {
        impl $crate::catalog_query_session::ParsedCatalogQueries<'_> {
            /// Supplies the selected physical definitions in canonical order.
            ///
            /// # Errors
            /// Returns input, source-evidence, Archive-change or cancellation errors.
            pub fn $method<T>(
                &self,
                selection: $crate::catalog_queries::CatalogRecordSelection,
                cancel: Option<&::p4kx_extraction::CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, $crate::CatalogError> {
                self.project(cancel, |archive, entry, forge| {
                    let origins = entry.records(archive)?;
                    let batch = $project(forge, &origins, selection, cancel)?;
                    let source_inventory = origins
                        .uses
                        .finish_with(|| $crate::catalog_query_session::checkpoint(cancel))?;
                    $crate::catalog_query_session::checkpoint(cancel)?;
                    Ok(inspect($snapshot {
                        build: archive.build().cloned(),
                        availability: batch.table.availability,
                        rows: batch.table.rows,
                        source_inventory,
                        coverage: batch.coverage,
                    }))
                })
            }
        }

        impl $crate::catalog_queries::ValuesOnly<'_, '_> {
            /// Supplies the selected definitions without field origins or dependency assessment.
            ///
            /// # Errors
            /// Returns input, Archive-change or cancellation errors.
            pub fn $method<T>(
                &self,
                selection: $crate::catalog_queries::CatalogRecordSelection,
                cancel: Option<&::p4kx_extraction::CancelToken>,
                inspect: impl FnOnce($crate::catalog_queries::RecordValues<'_, $row<'_>>) -> T,
            ) -> Result<T, $crate::CatalogError> {
                self.parsed.project(cancel, |archive, entry, forge| {
                    let origins = entry.record_values(archive)?;
                    let batch = $project(forge, &origins, selection, cancel)?;
                    Ok(inspect(batch.values(
                        archive,
                        cancel,
                        ::std::convert::identity,
                    )?))
                })
            }
        }
    };
}

pub(super) use record_family;
