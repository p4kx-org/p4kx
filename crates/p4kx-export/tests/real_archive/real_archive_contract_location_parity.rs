// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Bind direct owner queries to the complete location array and replay them without a Catalog.

use std::collections::BTreeSet;
use std::env;

use p4kx_export::catalog_queries::contract_locations::{
    ContractLocationSelection, ContractLocationSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogGuid, CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
    ParsedCatalogQueries,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{
    Archive, ArchiveWatch, Build, DataForge, DataForgeEntry, Record, TreeBuilder,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::markers::Sequence;
use super::pools::{self, Content};
use super::{
    OrderedRows, PRODUCER, RowDigest, TestResult, fingerprint, with_bound_measurement_from_producer,
};
use crate::real_archive_catalog_table_parity::{
    self as parity, Projection, digest_parity::WireDigest,
};
use crate::real_archive_marker_sequence;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_contract_location_positions.rs"]
mod positions;
#[path = "real_archive_contract_location_visit.rs"]
mod visit;

#[test]
#[ignore = "same Build: configure the installed Archive and sealed Normal Full producer"]
fn installed_contract_location_queries_match_complete_catalog() -> TestResult {
    let expected =
        with_bound_measurement_from_producer(&env::var(PRODUCER)?, |archive, measurement| {
            let (locations, claim) = query(archive, Check::Originals)?;
            let mut capture = parity::measurement::normal_capture();
            capture.project(pools::LOCATIONS, Projection::StreamRows(locations));
            let catalog = measurement.read_catalog(&capture)?;
            parity::check_row_array_count(&catalog, pools::LOCATIONS, locations.count)?;
            Ok(claim)
        })?;
    print_line(&format!("contractLocationMarkerExpected={expected}"));
    Ok(())
}

#[test]
#[ignore = "fresh process: configure the installed Build and P4KX_CONTRACT_LOCATION_MARKER_EXPECTED"]
fn installed_contract_location_queries_match_verified_markers() -> TestResult {
    let expected: Value =
        serde_json::from_str(&env::var("P4KX_CONTRACT_LOCATION_MARKER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| {
        let (_, observed) = query(archive, Check::Markers)?;
        assert_eq!(
            observed, expected,
            "complete physical owner and occurrence replay"
        );
        Ok(())
    })?;
    print_line(&format!("contractLocationMarkerVerified={expected}"));
    Ok(())
}

#[derive(Clone, Copy)]
enum Check {
    Originals,
    Markers,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Counts {
    declared: bool,
    owners: usize,
    empty: usize,
    occurrences: usize,
    repeated: usize,
    leftovers: usize,
}

fn query(archive: &Archive, check: Check) -> TestResult<(RowDigest, Value)> {
    let build = archive.build().ok_or("expected installed Build")?;
    let watch = ArchiveWatch::new(archive);
    let entry = DataForgeEntry::read(archive)?;
    let encrypted = crate::contract_location_query_sdk::encryption(&entry);
    let forge = entry.open()?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    compare_owners(&forge, &parsed, build, &watch, check, encrypted)
}

fn count_declarations(forge: &DataForge<'_>, name: &str) -> TestResult<Counts> {
    for declaration in forge.structs() {
        if declaration.name()? == name {
            return Ok(Counts {
                declared: true,
                ..Counts::default()
            });
        }
    }
    Ok(Counts::default())
}

fn compare_owners(
    forge: &DataForge<'_>,
    parsed: &ParsedCatalogQueries<'_>,
    build: &Build,
    watch: &ArchiveWatch,
    check: Check,
    encrypted: Option<bool>,
) -> TestResult<(RowDigest, Value)> {
    let mut canonical = Content::default();
    let mut leftovers = Content::default();
    let mut owners = OrderedRows::in_wire_order();
    let mut domains = serde_json::Map::new();
    let mut demand = BTreeSet::new();
    let mut total = 0;
    let mut declared = false;
    for kind in [
        Kind::Contracts,
        Kind::ContractTemplates,
        Kind::MissionBrokerEntries,
    ] {
        let rule = kind.rule().ok_or("physical mission family")?;
        let mut counts = count_declarations(forge, rule.type_name)?;
        declared |= counts.declared;
        for record in forge.records() {
            if record.type_name()? != rule.type_name || !rule.matches_path(record.record_path()?) {
                continue;
            }
            watch.check()?;
            if !counts.declared {
                return Err("mission owner without its source declaration".into());
            }
            // Direct selection admits physical leftovers that the published context excludes.
            let content = if kind != Kind::Contracts
                && is_kind_leftover(kind, record.record_path()?, record.name()?)
            {
                counts.leftovers += 1;
                &mut leftovers
            } else {
                &mut canonical
            };
            let selection = ContractLocationSelection::owner(record.index());
            parsed.with_contract_location_queries(selection, None, |result| -> TestResult {
                verify_owner(&result, &record, kind, build, check, encrypted)?;
                owners.append_row(observe(&result, content, &mut counts, &mut demand)?)
            })??;
        }
        total += counts.owners;
        domains.insert(rule.type_name.to_owned(), serde_json::to_value(counts)?);
    }
    report_demand(&demand)?;
    verify_missing(parsed, build, declared)?;
    watch.check()?;
    let locations = canonical.digest(false)?;
    let claim = json!({
        "dataset": "contractLocationQueries",
        "build": real_archive_marker_sequence::identity(build),
        "domains": domains,
        "owners": Sequence::read(&owners, total)?,
        "publishedRows": locations.count,
    });
    Ok((locations, claim))
}

fn verify_owner(
    result: &ContractLocationSnapshot<'_>,
    record: &Record<'_>,
    kind: Kind,
    build: &Build,
    check: Check,
    encrypted: Option<bool>,
) -> TestResult {
    if result.record_index != record.index()
        || result.owner_guid.map(CatalogGuid::get) != Some(record.guid())
        || result.build.as_ref() != Some(build)
        || !matches!(result.availability, DatasetAvailability::Available)
    {
        return Err("direct location owner identity, Build or availability differs".into());
    }
    if matches!(check, Check::Originals) {
        let tree = TreeBuilder::new().build(record)?;
        if let Err(error) = positions::verify(kind, &tree, result, encrypted) {
            return Err(
                format!("{} owner {}: {error}", record.type_name()?, record.index()).into(),
            );
        }
    }
    Ok(())
}

fn verify_missing(parsed: &ParsedCatalogQueries<'_>, build: &Build, declared: bool) -> TestResult {
    parsed.with_contract_location_queries(
        ContractLocationSelection::owner(u32::MAX),
        None,
        |result| -> TestResult {
            if !matches!(
                (declared, result.availability),
                (true, DatasetAvailability::Available) | (false, DatasetAvailability::Absent)
            ) || result.owner_guid.is_some()
                || !result.rows.is_empty()
                || !result.occurrences.is_empty()
                || result.record_index != u32::MAX
                || result.build.as_ref() != Some(build)
            {
                return Err(
                    "empty owner selection lost source-family availability or identity".into(),
                );
            }
            require_complete(&result)
        },
    )?
}

fn require_complete(result: &ContractLocationSnapshot<'_>) -> TestResult {
    parity::require_marker_inventory(&result.source_inventory)?;
    let coverage = &result.coverage;
    if !result.failures.is_empty()
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != 0
    {
        return Err(format!("incomplete location owner {}", result.record_index).into());
    }
    Ok(())
}

fn report_demand(indices: &BTreeSet<u32>) -> TestResult {
    let digest = fingerprint(serde_json::to_value(indices)?)?;
    print_line(&format!(
        "contractLocationTagDemand={}",
        json!({"count": indices.len(), "digest": digest})
    ));
    Ok(())
}

fn observe(
    result: &ContractLocationSnapshot<'_>,
    content: &mut Content,
    counts: &mut Counts,
    demand: &mut BTreeSet<u32>,
) -> TestResult<WireDigest> {
    require_complete(result)?;
    if result.tag_ancestry_surveyed {
        demand.insert(result.record_index);
    }
    let rows = content.merge(&result.rows)?;
    let mut occurrences = OrderedRows::in_wire_order();
    for occurrence in &result.occurrences {
        let guid = occurrence
            .query_guid
            .value()
            .ok_or("missing content GUID")?;
        let origin = occurrence.query_guid.origin();
        if !origin.source_uses_refs().is_empty() {
            return Err("direct occurrence retained physical uses".into());
        }
        occurrences.append_row(fingerprint(json!([
            occurrence.value_ordinal,
            guid.get().to_string(),
            origin.contains_encrypted_source(),
            origin.source_set_complete(),
        ]))?)?;
    }
    let count = result.occurrences.len();
    let digest = fingerprint(json!([
        result.record_index,
        result
            .owner_guid
            .ok_or("physical owner GUID")?
            .get()
            .to_string(),
        rows,
        Sequence::read(&occurrences, count)?,
    ]))?;
    counts.owners += 1;
    counts.empty += usize::from(count == 0);
    counts.occurrences += count;
    counts.repeated += count
        .checked_sub(result.rows.len())
        .ok_or("unreached location content")?;
    Ok(digest)
}
