// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries, ProvenanceMode,
};
use p4kx_extraction::{Build, DataForge, DataForgeEntry, SourceEncryption};

use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

#[path = "inventory_storage_compare.rs"]
mod compare;
#[path = "inventory_storage_oracle_tests.rs"]
mod oracle_tests;
#[path = "inventory_storage_selection.rs"]
mod selection;
#[path = "inventory_storage_units.rs"]
mod units;
#[path = "inventory_storage_values.rs"]
mod values;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
#[ignore = "real Archive: configure the installed Build and pass --ignored"]
fn inventory_occupancy_and_storage_trace_original_item_and_vehicle_owners() -> TestResult {
    equipment_input::with_archive(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let samples = selection::nominate(&forge)?;
        let encrypted = match entry.origin().encryption() {
            SourceEncryption::Encrypted => Some(true),
            SourceEncryption::Unencrypted => Some(false),
            _ => None,
        };
        let check = compare::Check::new(encrypted);
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_provenance_mode(ProvenanceMode::MarkersOnly);
        let parsed = session.parsed(None)?;
        let (bounds, storage) = verify_components(
            &forge,
            &parsed,
            samples.owners.iter().copied(),
            archive.build(),
            check,
        )?;
        verify_definitions(
            &forge,
            &parsed,
            samples.definitions.iter().copied(),
            archive.build(),
            check,
        )?;
        real_archive_verification::print_line(&format!(
            "Inventory source oracle (MarkersOnly): {} physical owners, {bounds} bounds rows, {storage} storage rows, {} linked definitions; wearable, Ship and stored metadata Bool checked",
            samples.owners.len(),
            samples.definitions.len(),
        ));
        Ok(())
    })
}

fn verify_components(
    forge: &DataForge<'_>,
    parsed: &ParsedCatalogQueries<'_>,
    owners: impl Iterator<Item = u32>,
    build: Option<&Build>,
    check: compare::Check,
) -> TestResult<(usize, usize)> {
    let mut bounds = 0;
    let mut storage = 0;
    for index in owners {
        let tree = forge
            .record(index)
            .ok_or("original inventory owner")?
            .tree()?;
        bounds += parsed.with_item_bounds(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                require_snapshot(
                    snapshot.build(),
                    build,
                    snapshot.availability(),
                    snapshot.coverage(),
                )?;
                compare::bounds(&tree, snapshot.rows(), check)
            },
        )??;
        storage += parsed.with_inventory_configurations(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                require_snapshot(
                    snapshot.build(),
                    build,
                    snapshot.availability(),
                    snapshot.coverage(),
                )?;
                compare::storage(&tree, snapshot.rows(), check)
            },
        )??;
    }
    Ok((bounds, storage))
}

fn verify_definitions(
    forge: &DataForge<'_>,
    parsed: &ParsedCatalogQueries<'_>,
    definitions: impl Iterator<Item = u32>,
    build: Option<&Build>,
    check: compare::Check,
) -> TestResult {
    for index in definitions {
        let tree = forge
            .record(index)
            .ok_or("original linked container")?
            .tree()?;
        parsed.with_inventory_containers(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                require_snapshot(
                    snapshot.build(),
                    build,
                    snapshot.availability(),
                    snapshot.coverage(),
                )?;
                compare::definition(&tree, snapshot.rows(), check)
            },
        )??;
    }
    Ok(())
}

fn require_snapshot(
    actual: Option<&Build>,
    expected: Option<&Build>,
    availability: DatasetAvailability,
    coverage: &CatalogRecordCoverage,
) -> TestResult {
    if expected.is_none()
        || actual != expected
        || !matches!(availability, DatasetAvailability::Available)
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || coverage.skipped_leftovers != 0
    {
        return Err("the selected inventory source has a foreign Build or incomplete scope".into());
    }
    Ok(())
}
