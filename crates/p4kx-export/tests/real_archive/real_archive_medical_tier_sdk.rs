// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::medical::MedicalItemTierSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, Kind, build_catalog_from};
use p4kx_extraction::{Archive, ArchiveWatch, DataForge, DataForgeEntry, Record, TreeBuilder};
use serde_json::Value;

use self::fields::Counts;
use crate::real_archive_auto_spawns::provenance::Origins;
use crate::real_archive_catalog_table_parity::{
    self, Origins as CatalogOrigins, Table, TestResult, first_difference, project_full_value,
    require_marker_inventory, wire_row,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_medical_tier_sdk_fields.rs"]
mod fields;

const FAMILY: &str = "MedicalItemTierConfig";
const BUILD: &str = "P4KX_MEDICAL_TIER_BUILD";
pub(crate) const TABLE: &str = "/definitions/medicalItemTierConfigs";

pub(crate) fn read_complete_table(
    archive: &Archive,
    origins: &mut CatalogOrigins,
) -> TestResult<Table> {
    with_complete(archive, |sdk| {
        real_archive_catalog_table_parity::capture_rows(
            sdk.availability,
            &sdk.rows,
            &sdk.source_inventory,
            origins,
            |row| {
                row.pointer("/recordIndex/value")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "required physical medical tier Record index".into())
            },
        )
    })
}

#[test]
#[ignore = "standalone cold query: configure the installed Archive and expected Build"]
fn installed_medical_tier_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| {
        with_complete(archive, |_| Ok(()))?;
        print_line("Medical Tier SDK cold query verified");
        Ok(())
    })
}

fn with_complete<T>(
    archive: &Archive,
    inspect: impl FnOnce(&MedicalItemTierSnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    session.with_medical_item_tier_configs(CatalogRecordSelection::All, None, |sdk| {
        verify_coverage(archive, &sdk)?;
        if sdk.rows.is_empty() {
            return Err(
                "the installed Build must contain a physical medical tier definition".into(),
            );
        }
        inspect(&sdk)
    })?
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_medical_tier_sdk_matches_original_physical_definitions() -> TestResult {
    let path = p4kx_testkit::real_archive_path().map_err(|_| "configure the original Archive")?;
    let key = p4kx_testkit::real_archive_key().map_err(|_| "configure the Archive key")?;
    let archive =
        Archive::open_with_key(path, Some(key)).map_err(|_| "open the original Archive")?;
    let build = std::env::var(BUILD)?;
    if archive
        .build()
        .is_none_or(|actual| actual.change_number() != build)
    {
        return Err("the Archive differs from the nominated medical tier Build".into());
    }
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    let entry = DataForgeEntry::read(&archive).map_err(|_| "read the original DataForge Entry")?;
    let forge = entry.open().map_err(|_| "open the original DataForge")?;
    let original = original_records(&forge, &watch)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    if forge.record(u32::MAX).is_some() {
        return Err("expected a physical index outside the original Record table".into());
    }
    verify_missing(&archive, &parsed)?;
    parsed.with_medical_item_tier_configs(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            verify_coverage(&archive, &snapshot)?;
            let status = verify_original(&archive, &entry, &forge, &watch, &original, &snapshot)?;
            if let Some(row) = snapshot.rows.first() {
                let index = *row
                    .source()
                    .record_index()
                    .value()
                    .ok_or("selected physical tier index")?;
                verify_point(&archive, &parsed, index, &wire_row(row)?)?;
            }
            watch.check()?;
            print_line(status);
            Ok(())
        },
    )?
}

fn original_records<'forge>(
    forge: &'forge DataForge<'_>,
    watch: &ArchiveWatch,
) -> TestResult<Vec<Record<'forge>>> {
    let mut owners = Vec::new();
    for record in forge.records() {
        watch.poll()?;
        if record
            .type_name()
            .map_err(|_| "classify the original medical tier family")?
            == FAMILY
        {
            owners.push(record);
        }
    }
    if owners.is_empty() {
        return Err("the nominated Build contains no physical medical tier definition".into());
    }
    owners.sort_by_cached_key(|record| (record.guid().to_string(), record.index()));
    Ok(owners)
}

fn verify_original<'source>(
    archive: &Archive,
    entry: &DataForgeEntry,
    forge: &'source DataForge<'source>,
    watch: &ArchiveWatch,
    original: &[Record<'source>],
    sdk: &MedicalItemTierSnapshot<'_>,
) -> TestResult<&'static str> {
    if original.len() != sdk.rows.len() {
        return Err("SDK and original medical tier family cardinality differ".into());
    }
    let mut counts = Counts::default();
    let mut trees = TreeBuilder::new();
    for (owner, projected) in original.iter().zip(&sdk.rows) {
        watch.poll()?;
        let header = projected.source();
        if header.guid().value() != Some(&owner.guid())
            || header.record_index().value() != Some(&owner.index())
            || header.source_type().value() != Some(&FAMILY)
            || header.record_path().value()
                != Some(
                    &owner
                        .record_path()
                        .map_err(|_| "read the original Record path")?,
                )
        {
            return Err("SDK medical tier physical Record or canonical order differs".into());
        }
        let record = trees
            .build(owner)
            .map_err(|_| "read the original medical tier Record")?;
        let filter = equipment_input::exact_record_path_filter(forge, owner.index(), FAMILY)?;
        let options = CatalogOptions {
            filter: Some(&filter),
            publication_mode: CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH)
        };
        let built = build_catalog_from(archive, entry, options.with_full_provenance())?;
        let catalog: Value = serde_json::from_slice(built.json())?;
        let origins = Origins::read(&catalog, entry.origin())?;
        let mut full = crate::catalog_v3_consumer::rows(&catalog, Kind::MedicalItemTierConfigs)?
            .iter()
            .find(|row| {
                row.pointer("/recordIndex/value").and_then(Value::as_u64)
                    == Some(u64::from(owner.index()))
            })
            .ok_or("the retained Catalog lacks the selected physical medical tier Record")?
            .clone();
        let _contributors = origins.with_resolved_contributors(&full)?;
        let result = fields::verify(forge, &record, &full, &origins)?;
        project_full_value(&mut full)?;
        if let Some(path) = first_difference(&full, &wire_row(projected)?) {
            return Err(
                format!("medical tier marker and retained Full payloads differ at {path}").into(),
            );
        }
        counts.checked_cells += result.checked_cells;
        counts.tier_slots += result.tier_slots;
    }
    tier_coverage_status(&counts)
}

fn tier_coverage_status(counts: &Counts) -> TestResult<&'static str> {
    match (counts.checked_cells, counts.tier_slots) {
        (0, 0) => Err("medical tier parity requires checked cells and tier slots".into()),
        (0, _) => Err("medical tier parity requires checked cells".into()),
        (_, 0) => Err("medical tier parity requires tier slots".into()),
        _ => Ok("Medical Tier SDK original parity verified"),
    }
}

#[test]
fn tier_coverage_requires_both_metrics_without_logging_their_values() -> TestResult {
    for (checked_cells, tier_slots, missing) in [
        (0, 0, "checked cells and tier slots"),
        (0, 1, "checked cells"),
        (1, 0, "tier slots"),
    ] {
        let error = tier_coverage_status(&Counts {
            checked_cells,
            tier_slots,
        })
        .expect_err("missing medical tier coverage must fail");
        assert_eq!(
            error.to_string(),
            format!("medical tier parity requires {missing}")
        );
    }
    let status = tier_coverage_status(&Counts {
        checked_cells: 1,
        tier_slots: 1,
    })?;
    assert_eq!(status, "Medical Tier SDK original parity verified");
    Ok(())
}

fn verify_point(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    index: u32,
    expected: &Value,
) -> TestResult {
    parsed.with_medical_item_tier_configs(
        CatalogRecordSelection::RecordIndex(index),
        None,
        |point| {
            verify_coverage(archive, &point)?;
            let [row] = point.rows.as_slice() else {
                return Err("a selected physical medical tier should return one row".into());
            };
            if let Some(path) = first_difference(expected, &wire_row(row)?) {
                return Err(
                    format!("medical tier full-family and exact query differ at {path}").into(),
                );
            }
            Ok(())
        },
    )?
}

fn verify_missing(archive: &Archive, parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    parsed.with_medical_item_tier_configs(
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |missing| {
            verify_coverage(archive, &missing)?;
            if !missing.rows.is_empty() {
                return Err("the missing index should return no medical tier rows".into());
            }
            Ok(())
        },
    )?
}

fn verify_coverage(archive: &Archive, sdk: &MedicalItemTierSnapshot<'_>) -> TestResult {
    require_marker_inventory(&sdk.source_inventory)?;
    let coverage = &sdk.coverage;
    if sdk.build.as_ref() != archive.build()
        || !matches!(sdk.availability, DatasetAvailability::Available)
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != 0
    {
        return Err(format!(
            "medical tier SDK did not establish same-Build and complete coverage: headers={} bodies={} fields={} leftovers={}",
            coverage.unreadable_headers.len(), coverage.unreadable_bodies.len(),
            coverage.incomplete_fields.len(), coverage.skipped_leftovers,
        ).into());
    }
    Ok(())
}
