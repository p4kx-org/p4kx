// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::fmt::Write as _;
use std::fs;

use p4kx_export::catalog_queries::starmap::{
    DatasetAvailability, StarmapObjectPlacementStatus, StarmapPlacement,
    read_container_system_roots, read_starmap_object_placement,
};
use p4kx_export::{Kind, StarmapTraversalBudget};
use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry, Guid};
use sha2::{Digest as _, Sha256};

use crate::real_archive_catalog_table_parity::{
    Table, TestResult, fingerprint, require_marker_inventory, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;
use crate::real_archive_verification::print_line;

const TABLE: &str = "/placements/starmapPlacements";
const RECORD: &str = "P4KX_STARMAP_PLACEMENT_RECORD";
const RECORDS: &str = "P4KX_STARMAP_PLACEMENT_RECORDS";
const EXPECTED: &str = "P4KX_STARMAP_PLACEMENT_EXPECTED";
const MANIFEST: &str = "P4KX_STARMAP_PLACEMENT_MANIFEST_SHA256";
const PRODUCER: &str = "P4KX_STARMAP_PLACEMENT_CATALOG_PRODUCER_REVISION";
const SHA256_TEXT_BYTES: usize = 64;

#[test]
#[ignore = "installed Archive: configure the Build, manifest, Record and retained placement claim"]
fn installed_starmap_placement_cold_query() -> TestResult {
    let index = env::var(RECORD)?.parse()?;
    let expected = env::var(EXPECTED)?;
    let manifest = expected_manifest()?;
    with_archive(|archive| {
        let watch = ArchiveWatch::new(archive);
        verify_manifest(archive, &manifest)?;
        let sample = read_placement(archive, index)?;
        verify_manifest(archive, &manifest)?;
        watch.check()?;
        let digest = marker_digest(&sample.row)?;
        let observed = verified_claim(index, &digest, &expected)?;
        print_line(&format!(
            "Starmap placement cold: rows=1 systems={} sourceUses=0 physicalSources=0 markerSha256={digest}",
            sample.systems,
        ));
        print_line(&format!("starmapPlacementObserved={observed}"));
        Ok(())
    })
}

#[test]
#[ignore = "same Build: configure a complete Full producer and two placed Records in different systems"]
fn installed_starmap_placements_match_retained_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    let selection = env::var(RECORDS)?;
    let indices = selected_records(&selection)?;
    let manifest = expected_manifest()?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        verify_manifest(archive, &manifest)?;
        let (indices, samples) = read_samples(archive, indices)?;
        let rows = samples
            .iter()
            .map(|sample| wire_row(&sample.row))
            .collect::<TestResult<_>>()?;
        let table = Table::selected_starmap_placement_markers(indices, rows)?;
        let report = measurement.verify_tables_with_retained_marker_origins([TABLE], &[table])?;
        verify_manifest(archive, &manifest)?;
        if report.rows != [indices.len()] || report.source_uses == 0 || report.physical_sources == 0
        {
            return Err("the retained witness lacks both rows or their original sources".into());
        }
        let [first, second] = samples;
        let first_digest = marker_digest(&first.row)?;
        let second_digest = marker_digest(&second.row)?;
        print_line(&format!(
            "Starmap placement retained parity: rows={} systems={} sourceUses={} physicalSources={} markerSha256={first_digest},{second_digest}",
            report.rows[0], first.systems, report.source_uses, report.physical_sources,
        ));
        for (index, digest) in indices.into_iter().zip([first_digest, second_digest]) {
            print_line(&format!(
                "starmapPlacementExpected={}",
                claim(index, &digest)
            ));
        }
        Ok(())
    })
}

fn claim(index: u32, digest: &str) -> String {
    format!("{index},{digest}")
}

fn verified_claim(index: u32, digest: &str, expected: &str) -> TestResult<String> {
    let observed = claim(index, digest);
    if observed != expected {
        return Err("the Starmap Record or its marker digest differs from retained parity".into());
    }
    Ok(observed)
}

fn selected_records(selection: &str) -> TestResult<[u32; 2]> {
    let (left, right) = selection
        .split_once(',')
        .ok_or("configure exactly two private physical Record indices")?;
    let records = [left.parse()?, right.parse()?];
    if records[0] == records[1] {
        return Err("choose two distinct physical Starmap Records".into());
    }
    Ok(records)
}

fn read_samples(archive: &Archive, indices: [u32; 2]) -> TestResult<([u32; 2], [Sample; 2])> {
    let mut originals = original_records(archive, indices)?;
    originals.sort_by_cached_key(|(index, guid)| (guid.to_string(), *index));
    let [(first_index, first_guid), (second_index, second_guid)] = originals;
    if first_guid == second_guid {
        return Err("the nominations select the same authored object GUID".into());
    }
    let first = read_placement(archive, first_index)?;
    let second = read_placement(archive, second_index)?;
    if first.row.object_guid().value().map(|guid| guid.get()) != Some(first_guid)
        || second.row.object_guid().value().map(|guid| guid.get()) != Some(second_guid)
    {
        return Err("a selected placement GUID differs from its original Record".into());
    }
    verify_distinct_systems(archive, &first, &second)?;
    Ok(([first_index, second_index], [first, second]))
}

fn original_records(archive: &Archive, indices: [u32; 2]) -> TestResult<[(u32, Guid); 2]> {
    let entry = DataForgeEntry::read(archive).map_err(|_| "read original DataForge Entry")?;
    let forge = entry.open().map_err(|_| "parse original DataForge Entry")?;
    let rule = Kind::StarmapObjects
        .rule()
        .ok_or("missing Starmap Record rule")?;
    let read = |index| -> TestResult<(u32, Guid)> {
        let record = forge
            .record(index)
            .ok_or("missing original Starmap Record")?;
        let path = record
            .record_path()
            .map_err(|_| "read original Starmap Record path")?;
        if record.type_name().ok() != Some(rule.type_name) || !rule.matches_path(path) {
            return Err("the original Record must be a physical Starmap object".into());
        }
        Ok((record.index(), record.guid()))
    };
    Ok([read(indices[0])?, read(indices[1])?])
}

struct Sample {
    row: StarmapPlacement,
    systems: usize,
}

fn read_placement(archive: &Archive, index: u32) -> TestResult<Sample> {
    let snapshot =
        read_starmap_object_placement(archive, index, StarmapTraversalBudget::new(), None)
            .map_err(|_| "read the selected Starmap placement SDK row")?;
    require_marker_inventory(&snapshot.source_inventory)?;
    let coverage = &snapshot.record_coverage;
    if snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot.record_index != index
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || !matches!(snapshot.status, StarmapObjectPlacementStatus::Placed)
    {
        return Err(
            "the SDK must establish one placed physical object in the matching Build".into(),
        );
    }
    let traversal = snapshot
        .traversal
        .ok_or("missing original root traversal")?;
    if !traversal.is_complete() || traversal.systems < 2 {
        return Err("the placement needs complete traversal of the installed systems".into());
    }
    let [row]: [StarmapPlacement; 1] = snapshot
        .rows
        .try_into()
        .map_err(|_| "expected one canonical placement row")?;
    if row.object_record_index().value() != Some(&index)
        || row.object_guid().value().is_none()
        || row.system().value().is_none_or(String::is_empty)
        || row
            .position()
            .value()
            .is_none_or(|xyz| !xyz.iter().all(|value| value.is_finite()))
    {
        return Err("the SDK row must retain a physical owner, system and finite position".into());
    }
    Ok(Sample {
        row,
        systems: traversal.systems,
    })
}

fn verify_distinct_systems(archive: &Archive, first: &Sample, second: &Sample) -> TestResult {
    let roots = read_container_system_roots(archive, None)
        .map_err(|_| "read the original system root inventory")?;
    require_marker_inventory(&roots.source_inventory)?;
    let [left, right] = [first, second].map(|sample| {
        sample
            .row
            .system()
            .value()
            .ok_or("the selected placement lacks a system")
    });
    let (left, right) = (left?, right?);
    if roots.build.as_ref() != archive.build()
        || !roots.is_complete()
        || first.systems != roots.roots.len()
        || second.systems != roots.roots.len()
        || left == right
        || [left, right].into_iter().any(|system| {
            !roots.roots.iter().any(|root| {
                root.system
                    .value()
                    .is_some_and(|present| present.as_str() == system)
            })
        })
    {
        return Err(
            "the selected placements need two different systems in the complete root census".into(),
        );
    }
    Ok(())
}

fn expected_manifest() -> TestResult<String> {
    let expected = env::var(MANIFEST)?;
    if expected.len() != SHA256_TEXT_BYTES || !expected.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("configure the exact installed Build manifest SHA-256".into());
    }
    Ok(expected)
}

fn verify_manifest(archive: &Archive, expected: &str) -> TestResult {
    let bytes = fs::read(archive.path().with_file_name("build_manifest.id"))
        .map_err(|_| "read the installed Build manifest")?;
    if !hex_digest(Sha256::digest(bytes).into())?.eq_ignore_ascii_case(expected) {
        return Err(
            "the installed Build manifest digest differs from the nominated delivery".into(),
        );
    }
    Ok(())
}

fn marker_digest(row: &StarmapPlacement) -> TestResult<String> {
    Ok(hex_digest(fingerprint(wire_row(row)?)?)?)
}

fn hex_digest(digest: [u8; 32]) -> Result<String, std::fmt::Error> {
    let mut text = String::with_capacity(SHA256_TEXT_BYTES);
    for byte in digest {
        write!(text, "{byte:02x}")?;
    }
    Ok(text)
}

#[test]
fn cold_starmap_claim_binds_the_record_and_marker_digest() -> TestResult {
    let digest = "a".repeat(SHA256_TEXT_BYTES);
    let expected = format!("7,{digest}");
    assert_eq!(
        verified_claim(7, &digest, &expected)?,
        expected,
        "the matching pair is retained"
    );
    assert!(
        verified_claim(9, &digest, &expected).is_err(),
        "another physical Record cannot reuse the digest"
    );
    let other = "b".repeat(SHA256_TEXT_BYTES);
    assert!(
        verified_claim(7, &other, &expected).is_err(),
        "a changed marker digest invalidates the selected Record"
    );
    Ok(())
}
