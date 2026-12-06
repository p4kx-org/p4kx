// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;

use p4kx_export::catalog_queries::equipment::{self, FacilitySnapshot};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, GameTextRef,
};
use p4kx_extraction::Archive;

use crate::real_archive_catalog_table_parity::{self as parity, Table, TestResult};
use crate::real_archive_marker_sequence::{self as markers, MarkerSequence, RecordClaim};
use crate::real_archive_resource_configurations_sdk as resources;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification as report;

const TABLE: &str = "/configurations/facilities";
const PRODUCER: &str = "P4KX_FACILITY_CATALOG_PRODUCER_REVISION";

#[test]
#[ignore = "installed Archive: run separately with the nominated Build"]
fn installed_facilities_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| {
        read(archive, |snapshot| {
            let owners = snapshot.rows();
            let rows: usize = owners.iter().map(|owner| owner.facilities.len()).sum();
            report::print_line(&format!(
                "Facility SDK cold: owners={} rows={rows} skippedLeftovers={} sourceUses=0 physicalSources=0",
                owners.len(),
                snapshot.coverage().skipped_leftovers,
            ));
            Ok(())
        })
    })
}

#[test]
#[ignore = "same Build: configure the completed Normal Full producer"]
fn installed_facilities_match_retained_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    let (claim, labels) =
        parity::with_bound_measurement_from_producer(&revision, |archive, measurement| {
            let mut texts = parity::ScopedTextProof::default();
            let (table, claim, labels) = localized(archive, |snapshot| {
                texts.retain_markers(snapshot.public_names(), snapshot.game_texts())?;
                Ok((
                    capture(snapshot)?,
                    marker_claim(snapshot)?,
                    label_claim(snapshot)?,
                ))
            })?;
            let counts = measurement.verify_table_scope_with_retained_marker_origins(
                [TABLE],
                &[table],
                &[],
                Some(&texts),
            )?;
            if counts.source_uses == 0 || counts.physical_sources == 0 {
                return Err("the Full facility rows must resolve to original sources".into());
            }
            report::print_line(&format!(
                "Facility SDK parity: rows={} sourceUses={} physicalSources={}",
                counts.rows[0], counts.source_uses, counts.physical_sources,
            ));
            Ok((claim, labels))
        })?;
    report::print_line(&format!("facilityLabelsExpected={labels}"));
    claim.report();
    Ok(())
}

#[test]
#[ignore = "installed Archive: verify all Facility marker rows in a separate SDK process"]
fn installed_facility_marker_cold_query() -> TestResult {
    markers::cold_records(TABLE, |archive| read(archive, marker_claim))
}

#[test]
#[ignore = "installed Archive: verify localized Facility rows and injury labels in a fresh process"]
fn installed_localized_facility_marker_cold_query() -> TestResult {
    let expected: serde_json::Value =
        serde_json::from_str(&env::var("P4KX_FACILITY_LABELS_EXPECTED")?)?;
    markers::cold_records(TABLE, |archive| {
        localized(archive, |snapshot| {
            if label_claim(snapshot)? != expected {
                return Err("the localized Medical Bed injury labels differ".into());
            }
            marker_claim(snapshot)
        })
    })?;
    report::print_line(&format!("facilityLabelsVerified={expected}"));
    Ok(())
}

fn label_claim(snapshot: &FacilitySnapshot<'_>) -> TestResult<serde_json::Value> {
    let build = snapshot.build().ok_or("missing facility Build")?;
    MarkerSequence::from_rows(snapshot.game_texts())?.record_value(
        "/texts/gameTexts",
        markers::identity(build),
        snapshot.coverage().skipped_leftovers,
    )
}

fn marker_claim(snapshot: &FacilitySnapshot<'_>) -> TestResult<RecordClaim> {
    let mut sequence = MarkerSequence::default();
    for owner in snapshot.rows() {
        for facility in &owner.facilities {
            sequence.observe(facility)?;
        }
    }
    RecordClaim::new(
        TABLE,
        snapshot.build(),
        snapshot.coverage().skipped_leftovers,
        sequence,
    )
}

fn read<T>(
    archive: &Archive,
    inspect: impl FnOnce(&FacilitySnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    equipment::with_facilities(archive, CatalogRecordSelection::All, None, |snapshot| {
        validate(archive, &snapshot)?;
        inspect(&snapshot)
    })?
}

fn localized<T>(
    archive: &Archive,
    inspect: impl FnOnce(&FacilitySnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    let session = CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
    session.with_facilities(CatalogRecordSelection::All, None, |snapshot| {
        validate(archive, &snapshot)?;
        verify_injury_text_ids(&snapshot)?;
        inspect(&snapshot)
    })?
}

pub(crate) fn verify_injury_text_ids(snapshot: &FacilitySnapshot<'_>) -> TestResult {
    let mut expected = HashSet::new();
    for facility in snapshot.rows().iter().flat_map(|owner| &owner.facilities) {
        let Some(names) = facility.surgery_names().and_then(|field| field.value()) else {
            continue;
        };
        for region in [
            names.head(),
            names.torso(),
            names.left_arm(),
            names.right_arm(),
            names.left_leg(),
            names.right_leg(),
        ] {
            if let Some(labels) = region.value() {
                for field in [labels.injury(), labels.major(), labels.deadly()] {
                    if let Some(id) = field.value() {
                        expected.insert(id.as_str());
                    }
                }
            }
        }
    }
    let actual = snapshot
        .game_texts()
        .iter()
        .map(|text| text.id().value().map(GameTextRef::as_str));
    if !snapshot.public_names().is_empty() || !markers::matches_text_ids(expected, actual) {
        return Err("facility text rows differ from their injury references".into());
    }
    Ok(())
}

fn validate(archive: &Archive, snapshot: &FacilitySnapshot<'_>) -> TestResult {
    parity::require_marker_inventory(snapshot.source_inventory())?;
    if snapshot.build() != archive.build()
        || !matches!(snapshot.availability(), DatasetAvailability::Available)
        || snapshot.rows().is_empty()
    {
        return Err("expected facility owners on the nominated Build".into());
    }
    require_readable(snapshot.coverage())?;
    for owner in snapshot.rows() {
        if owner.facilities.is_empty() {
            return Err("a selected owner has no facility".into());
        }
        require_readable(&owner.dependency_coverage)?;
    }
    Ok(())
}

fn require_readable(coverage: &CatalogRecordCoverage) -> TestResult {
    if !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
    {
        return Err("the facility owner or its capacity dependency is incomplete".into());
    }
    Ok(())
}

fn capture(snapshot: &FacilitySnapshot<'_>) -> TestResult<Table> {
    let rows: Vec<_> = snapshot
        .rows()
        .iter()
        .flat_map(|owner| &owner.facilities)
        .collect();
    parity::capture_marker_rows(
        snapshot.availability(),
        &rows,
        snapshot.source_inventory(),
        resources::component_identity,
    )
}
