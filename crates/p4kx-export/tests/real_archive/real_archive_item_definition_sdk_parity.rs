// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::VecDeque;
use std::env;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::equipment::{
    EquipmentVisitSummary, ItemDefinition, ItemDefinitionSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{Archive, Checksum, DataForgeEntry, Guid};
use sha2::{Digest as _, Sha256};

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, require_marker_inventory,
    update_json_digest, wire_row, with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

const DATASET: &str = "/definitions/items";
const PRODUCER: &str = "P4KX_ITEM_DEFINITION_CATALOG_PRODUCER_REVISION";

#[test]
#[ignore = "installed Archive: configure the expected Build for the complete Item visitor"]
fn installed_item_definition_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
        visit(archive, &session, |_, _, _| Ok(())).map(|_| ())
    })
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_item_definitions_match_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut proof = StreamedDefinitionDigests::new(scratch.path(), [DefinitionOwner::Record]);
        proof.retain_sorted_markers(0, |retain| {
            let entry = DataForgeEntry::read(archive)?;
            let mut expected = Owners::read(&entry)?;
            let session = CatalogQuerySession::from_entry(
                archive,
                &entry,
                CatalogLanguageSelection::AllAvailable,
                None,
            )?;
            let summary = visit(archive, &session, |index, guid, row| {
                expected.observe(index, guid)?;
                // Full stages definitions by canonical GUID text, breaking ties by physical index.
                retain((guid.to_string(), index), wire_row(row)?)
            })?;
            expected.finish(summary.coverage().skipped_leftovers)?;
            Ok(summary.availability())
        })?;
        let counts = proof.compare_with_retained_origins(measurement, DATASET)?;
        print_line(&format!(
            "complete Item definition SDK parity: rows={} sourceUses={} physicalSources={}",
            counts.rows[0], counts.source_uses, counts.physical_sources
        ));
        Ok(())
    })
}

fn visit(
    archive: &Archive,
    session: &CatalogQuerySession<'_>,
    mut inspect: impl FnMut(u32, Guid, &ItemDefinition<'_>) -> TestResult,
) -> TestResult<EquipmentVisitSummary> {
    let mut previous = None;
    let mut owners = 0_usize;
    let mut hash = Sha256::new();
    let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
    let summary = session.parsed(None)?.visit_item_definitions(
        selection,
        None,
        |index, snapshot| -> TestResult {
            if previous.is_some_and(|last| last >= index)
                || snapshot.build().is_none()
                || snapshot.build() != archive.build()
                || !matches!(snapshot.availability(), DatasetAvailability::Available)
            {
                return Err("unexpected Item owner order, Build or availability".into());
            }
            let [row] = snapshot.rows() else {
                return Err("each admitted Item must yield one physical definition".into());
            };
            if row.source().record_index().value() != Some(&index) {
                return Err("Item definition differs from its callback Record".into());
            }
            let guid = row
                .source()
                .guid()
                .value()
                .copied()
                .ok_or("missing Item definition GUID")?;
            require_marker_inventory(snapshot.source_inventory())?;
            update_json_digest(&mut hash, row)?;
            hash.update(b"\n");
            inspect(index, guid, row)?;
            previous = Some(index);
            owners += 1;
            Ok(())
        },
    )?;
    let coverage = summary.coverage();
    if owners == 0
        || owners != summary.owner_count()
        || owners != summary.row_count()
        || !matches!(summary.availability(), DatasetAvailability::Available)
        || !summary.missing_record_indices().is_empty()
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
    {
        return Err(format!(
            "incomplete Item definition visit: callbacks={owners} owners={} rows={} missing={} unreadableHeaders={} unreadableBodies={} incompleteFields={}",
            summary.owner_count(), summary.row_count(), summary.missing_record_indices().len(),
            coverage.unreadable_headers.len(), coverage.unreadable_bodies.len(), coverage.incomplete_fields.len()
        ).into());
    }
    let digest = Checksum::Sha256(hash.finalize().into()).hex();
    print_line(&format!(
        "Item definition SDK: dataset={DATASET} owners={owners} rows={} skippedLeftovers={} inventoryUses=0 inventorySources=0 markerSha256={digest}",
        summary.row_count(),
        coverage.skipped_leftovers
    ));
    Ok(summary)
}

#[derive(Default)]
struct Owners {
    pending: VecDeque<(u32, Guid)>,
    excluded: usize,
}

impl Owners {
    fn read(entry: &DataForgeEntry) -> TestResult<Self> {
        let forge = entry.open()?;
        let rule = Kind::Items.rule().ok_or("missing Item rule")?;
        let mut owners = Self::default();
        for record in forge.records() {
            if record.type_name()? != rule.type_name {
                continue;
            }
            let path = record.record_path()?;
            if !rule.matches_path(path) {
                continue;
            }
            if p4kx_export::is_kind_leftover(Kind::Items, path, record.name()?) {
                owners.excluded += 1;
            } else {
                owners.pending.push_back((record.index(), record.guid()));
            }
        }
        Ok(owners)
    }

    fn observe(&mut self, index: u32, guid: Guid) -> TestResult {
        if self.pending.pop_front() != Some((index, guid)) {
            return Err("Item visitor differs from the original physical header sequence".into());
        }
        Ok(())
    }

    fn finish(&self, skipped: usize) -> TestResult {
        if !self.pending.is_empty() || skipped != self.excluded {
            return Err(format!(
                "Item census differs: remaining={} skipped={skipped} expectedSkipped={}",
                self.pending.len(),
                self.excluded
            )
            .into());
        }
        Ok(())
    }
}

#[test]
fn requires_each_physical_owner_and_the_reviewed_exclusions() -> TestResult {
    let guid = "00000000-0000-0000-0000-000000000001".parse::<Guid>()?;
    let mut owners = Owners {
        pending: VecDeque::from([(2, guid), (7, guid)]),
        excluded: 1,
    };
    owners.observe(2, guid)?;
    assert!(
        owners.finish(1).is_err(),
        "a second physical owner with the same GUID is required"
    );
    owners.observe(7, guid)?;
    assert!(owners.finish(0).is_err(), "a missing exclusion must fail");
    owners.finish(1)?;
    assert!(
        owners.observe(7, guid).is_err(),
        "the visitor cannot repeat a physical owner"
    );
    Ok(())
}
