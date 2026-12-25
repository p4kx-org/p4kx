// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{ArchiveValuesOnly, ShipBaseValues};
use p4kx_export::{
    BuiltShipBase, CatalogError, CatalogPhase, CatalogProgress, Filter, ShipBaseError,
    ShipBaseOptions, SourceKind,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, EvidenceStatus};

use rayon::ThreadPoolBuilder;

use super::TestResult;
use crate::ship_base_fixture;

fn open(directory: &Path) -> TestResult<Archive> {
    let path = ship_base_fixture::write_archive(directory)?;
    Ok(Archive::open_with_key(
        path,
        Some(p4kx_testkit::test_key()),
    )?)
}

fn check(values: &ShipBaseValues, checked: &BuiltShipBase) {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "unassessed read"
    );
    assert_eq!(
        values.rows.len(),
        checked.ships().len(),
        "same selected ships"
    );
    assert_eq!(values.failures, checked.failures(), "same failed Records");
    assert_eq!(values.skipped, checked.skipped(), "same excluded leftovers");
    let pairs = values.rows.iter().zip(checked.rows_with_evidence());
    for (row, (base, evidence)) in pairs {
        assert!(
            matches!(row.evidence, EvidenceStatus::Unassessed),
            "unassessed row"
        );
        assert_eq!(
            row.record_index,
            evidence.record_index(),
            "same physical Record"
        );
        assert_eq!(
            &row.base, base,
            "same measurements and Loadout for {}",
            base.class_name
        );
    }
}

#[test]
fn archive_and_bound_entry_keep_all_standalone_values() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(directory.path())?;
    let entry = DataForgeEntry::read(&archive)?;
    let reader = ArchiveValuesOnly::new(&archive);
    let options = ShipBaseOptions::new(UNIX_EPOCH);
    let values = reader.read_ship_base(&options)?;
    let bound = reader.read_ship_base_from(&entry, &options)?;
    let checked = p4kx_export::build_ship_base_from(&archive, &entry, &options)?;
    assert_eq!(checked.ships().len(), 9, "fixture ships");
    assert_eq!(checked.skipped(), 3, "fixture leftovers");
    check(&values, &checked);
    check(&bound, &checked);
    Ok(())
}

#[test]
fn nested_archive_keeps_default_ports_and_xml_includes() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = ship_base_fixture::write_nested_vehicle_provenance_archive(folder.path())?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let container = archive.entries().first().ok_or("nested Archive")?;
    let nested = archive.open_container(container)?;
    let entry = DataForgeEntry::read(&nested)?;
    let options = ShipBaseOptions::new(UNIX_EPOCH);
    let reader = ArchiveValuesOnly::new(&nested);
    let values = reader.read_ship_base_from(&entry, &options)?;
    let checked = p4kx_export::build_ship_base_from(&nested, &entry, &options)?;
    check(&values, &checked);
    let ports = || values.rows.iter().flat_map(|row| &row.base.loadout);
    assert!(
        ports().any(|port| port.origin == "port_default"),
        "default supplier"
    );
    assert!(
        ports()
            .filter_map(|port| port.supplied_by.as_ref())
            .any(|source| {
                source.kind == SourceKind::LoadoutXml
                    && source.file.ends_with("ship-base-identity-items.xml")
            }),
        "included XML supplier"
    );
    Ok(())
}

#[test]
fn checked_fleet_reuses_guid_paths_across_batches() -> TestResult {
    use std::ptr;

    let directory = tempfile::tempdir()?;
    let archive = open(directory.path())?;
    let checked = p4kx_export::build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    assert_eq!(checked.ships().len(), 9, "multiple reader batches");
    let mut paths = checked.rows_with_evidence().map(|(_, evidence)| {
        evidence
            .field_origins()
            .iter()
            .find(|(path, _)| path.as_str() == "/guid")
            .map(|(path, _)| path)
            .ok_or("missing ship GUID path")
    });
    let first = paths.next().ok_or("first ship")??;
    for path in paths {
        assert!(ptr::eq(first, path?), "one GUID key per checked fleet");
    }
    Ok(())
}

#[test]
fn checked_fleet_cancellation_stops_within_the_active_batch() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(directory.path())?;
    for (workers, limit) in [(1, 1), (8, 2)] {
        let pool = ThreadPoolBuilder::new().num_threads(workers).build()?;
        let cancel = CancelToken::default();
        let calls = AtomicUsize::new(0);
        let stop = |progress: CatalogProgress| {
            assert_eq!(progress.records_total, 9, "unfiltered fleet");
            calls.fetch_add(1, Ordering::Relaxed);
            cancel.cancel();
        };
        let mut options = ShipBaseOptions::new(UNIX_EPOCH);
        options.cancel = Some(&cancel);
        options.progress = Some(&stop);
        let result = pool.install(|| p4kx_export::build_ship_base(&archive, &options));
        assert!(
            matches!(result, Err(ShipBaseError::Cancelled)),
            "cancel the checked read in the pool with {workers} workers"
        );
        assert!(
            (1..=limit).contains(&calls.load(Ordering::Relaxed)),
            "only records in the active batch may complete with {workers} workers"
        );
    }
    Ok(())
}

#[test]
fn filtered_progress_can_cancel_the_final_record() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(directory.path())?;
    let reader = ArchiveValuesOnly::new(&archive);
    let selected = Filter::new("acme_alpha");
    let mut options = ShipBaseOptions::new(UNIX_EPOCH);
    options.filter = Some(&selected);
    let checked = p4kx_export::build_ship_base(&archive, &options)?;
    let calls = AtomicUsize::new(0);
    let progress = |event: CatalogProgress| {
        assert_eq!(event.phase, CatalogPhase::Records, "ship selection");
        assert_eq!(event.records_done, 1, "one selected Record finished");
        assert_eq!(event.records_total, 1, "leftovers do not count as reads");
        calls.fetch_add(1, Ordering::Relaxed);
    };
    options.progress = Some(&progress);
    let filtered = reader.read_ship_base(&options)?;
    check(&filtered, &checked);
    assert_eq!(calls.load(Ordering::Relaxed), 1, "one completion callback");
    let cancel = CancelToken::default();
    let stop = |_| cancel.cancel();
    options.progress = Some(&stop);
    options.cancel = Some(&cancel);
    assert!(
        matches!(
            reader.read_ship_base(&options),
            Err(CatalogError::Cancelled)
        ),
        "cancellation in the final callback invalidates the result"
    );
    Ok(())
}

#[test]
fn identical_foreign_bytes_and_a_changed_archive_are_rejected() -> TestResult {
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    p4kx_testkit::write_build_manifest(first.path(), "test-main", "5.0.0", "12345", "ship")?;
    let archive = open(first.path())?;
    let entry = DataForgeEntry::read(&archive)?;
    let foreign = open(second.path())?;
    let mut options = ShipBaseOptions::new(UNIX_EPOCH);
    assert!(
        matches!(
            ArchiveValuesOnly::new(&foreign).read_ship_base_from(&entry, &options),
            Err(CatalogError::SourceOriginMismatch)
        ),
        "same bytes are insufficient for a bound Entry"
    );
    let selected = Filter::new("acme_alpha");
    let change = |_| {
        p4kx_testkit::write_build_manifest(first.path(), "test-main", "5.0.0", "12346", "ship")
            .expect("change the Build during the selected read");
    };
    options.filter = Some(&selected);
    options.progress = Some(&change);
    assert!(
        matches!(
            ArchiveValuesOnly::new(&archive).read_ship_base_from(&entry, &options),
            Err(CatalogError::ArchiveChanged(_))
        ),
        "a manifest change during projection invalidates even a decoded Entry"
    );
    Ok(())
}
