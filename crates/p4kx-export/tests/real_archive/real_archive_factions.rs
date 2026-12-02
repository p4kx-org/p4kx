// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{
    DataForge, DataForgeEntry, Guid, Record, TreeBuilder, Value as Original, ValueError,
};
use serde::Serialize;
use serde_json::Value;

use crate::catalog_v3_consumer::source_values::marker_source_value;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_faction_scenario_tests.rs"]
mod scenario_tests;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const FLAG_FIELDS: [&str; 4] = [
    "ableToArrest",
    "policesLawfulTrespass",
    "policesCriminality",
    "noLegalRights",
];

#[derive(Default)]
struct ScenarioCounts {
    records: usize,
    slots: usize,
    resolved: usize,
    dangling: usize,
}

#[test]
#[ignore = "real Archive: configure the installed Build and pass --ignored"]
fn faction_definitions_and_incoming_scenario_links_match_the_original_records() -> TestResult {
    equipment_input::with_archive(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        let factions = parsed.with_factions(CatalogRecordSelection::All, None, |snapshot| {
            if snapshot.build() != archive.build() {
                return Err("Faction snapshot belongs to a different Build".into());
            }
            require_readable(snapshot.availability(), snapshot.coverage())?;
            verify_factions(&forge, snapshot.rows())
        })??;
        let counts =
            parsed.with_contract_scenarios(CatalogRecordSelection::All, None, |snapshot| {
                if snapshot.build.as_ref() != archive.build() {
                    return Err("Scenario snapshot belongs to a different Build".into());
                }
                require_readable(snapshot.availability, &snapshot.coverage)?;
                verify_scenarios(&forge, &snapshot.rows, &factions)
            })??;
        if counts.resolved == 0 {
            return Err("the configured Build has no verified incoming Faction reference".into());
        }
        print_line(&format!(
            "Faction source oracle (MarkersOnly): {} physical Factions, {} ScenarioProgress Records, {} authored tier slots, {} resolved and {} dangling Faction references",
            factions.len(),
            counts.records,
            counts.slots,
            counts.resolved,
            counts.dangling
        ));
        Ok(())
    })
}

fn require_readable(
    availability: DatasetAvailability,
    coverage: &CatalogRecordCoverage,
) -> TestResult {
    if !matches!(availability, DatasetAvailability::Available)
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
    {
        return Err("the query did not establish the selected physical Record inventory".into());
    }
    Ok(())
}

fn record_indices(forge: &DataForge<'_>, kind: Kind) -> TestResult<BTreeSet<u32>> {
    let rule = kind
        .rule()
        .ok_or("expected an original Record selection rule")?;
    let mut indices = BTreeSet::new();
    for record in forge.records() {
        if record.type_name()? != rule.type_name {
            continue;
        }
        let path = record.record_path()?;
        if rule.matches_path(path) && !is_kind_leftover(kind, path, record.name()?) {
            indices.insert(record.index());
        }
    }
    Ok(indices)
}

fn verify_factions(forge: &DataForge<'_>, rows: &[impl Serialize]) -> TestResult<BTreeSet<u32>> {
    let expected = record_indices(forge, Kind::Factions)?;
    if expected.is_empty() {
        return Err("the configured Build has no original Faction Records".into());
    }
    let mut recorded = BTreeSet::new();
    let mut order = Vec::new();
    let mut trees = TreeBuilder::new();
    for row in rows {
        let row = serde_json::to_value(row)?;
        let index = record_index(&row)?;
        if !recorded.insert(index) || !expected.contains(&index) {
            return Err("unexpected or repeated physical Faction Record".into());
        }
        let record = forge.record(index).ok_or("original Faction Record")?;
        check_header(&row, &record)?;
        order.push((record.guid().to_string(), index));
        let tree = trees.build(&record)?;
        for field in FLAG_FIELDS
            .into_iter()
            .chain(["defaultReaction", "factionType"])
        {
            check_scalar(&row, field, tree.field(field))?;
        }
    }
    assert_eq!(
        recorded, expected,
        "the query accounts for the exact physical Faction family"
    );
    assert!(
        order.is_sorted(),
        "GUID and physical ordinal define Faction order"
    );
    Ok(recorded)
}

fn record_index(row: &Value) -> TestResult<u32> {
    let index = value_at_state(row, "recordIndex", "present")?
        .as_u64()
        .ok_or("physical Record index")?;
    Ok(u32::try_from(index)?)
}

fn check_header(row: &Value, record: &Record<'_>) -> TestResult {
    let guid = value_at_state(row, "guid", "present")?.as_str();
    let path = value_at_state(row, "recordPath", "present")?.as_str();
    if guid != Some(record.guid().to_string().as_str()) || path != Some(record.record_path()?) {
        return Err("typed Record header differs from the original GUID or path".into());
    }
    Ok(())
}

fn check_scalar(row: &Value, field: &str, original: Option<&Original<'_>>) -> TestResult {
    match original {
        Some(Original::Bool(value)) => {
            assert_eq!(
                value_at_state(row, field, "present")?.as_bool(),
                Some(*value),
                "original Faction flag {field}"
            );
        }
        Some(Original::Enum(value)) => {
            assert_eq!(
                value_at_state(row, field, "present")?.as_str(),
                Some(*value),
                "original Faction enum label {field}"
            );
        }
        other => {
            value_at_state(row, field, non_present_state(other))?;
        }
    }
    Ok(())
}

fn verify_scenarios(
    forge: &DataForge<'_>,
    rows: &[impl Serialize],
    factions: &BTreeSet<u32>,
) -> TestResult<ScenarioCounts> {
    let mut remaining = record_indices(forge, Kind::ContractScenarios)?;
    let mut counts = ScenarioCounts {
        records: remaining.len(),
        ..ScenarioCounts::default()
    };
    let mut trees = TreeBuilder::new();
    for row in rows {
        let row = serde_json::to_value(row)?;
        let index = record_index(&row)?;
        if !remaining.remove(&index) {
            return Err("unexpected or repeated physical ScenarioProgress Record".into());
        }
        let record = forge
            .record(index)
            .ok_or("original ScenarioProgress Record")?;
        check_header(&row, &record)?;
        let tree = trees.build(&record)?;
        check_tiers(
            &row,
            tree.field("factionRewardTiers"),
            factions,
            &mut counts,
        )?;
    }
    if !remaining.is_empty() {
        return Err("query omitted an original ScenarioProgress Record".into());
    }
    Ok(counts)
}

fn check_tiers(
    row: &Value,
    original: Option<&Original<'_>>,
    factions: &BTreeSet<u32>,
    counts: &mut ScenarioCounts,
) -> TestResult {
    let Some(Original::Array(originals)) = original else {
        value_at_state(row, "factionRewardTiers", non_present_state(original))?;
        return Ok(());
    };
    let tiers = value_at_state(row, "factionRewardTiers", "present")?
        .as_array()
        .ok_or("projected faction reward tiers")?;
    if tiers.len() != originals.len() {
        return Err("scenario tier cardinality differs from the original".into());
    }
    counts.slots += originals.len();
    for (tier, original) in tiers.iter().zip(originals.iter()) {
        if let Original::Struct(original) = original {
            let payload = carrier_value(tier, "present")?;
            check_faction_link(payload, original.field("faction"), factions, counts)?;
        } else {
            carrier_value(tier, non_present_state(Some(original)))?;
        }
    }
    Ok(())
}

fn check_faction_link(
    tier: &Value,
    original: Option<&Original<'_>>,
    factions: &BTreeSet<u32>,
    counts: &mut ScenarioCounts,
) -> TestResult {
    match original {
        Some(Original::Reference(target)) if target.location().is_none() => {
            let link = value_at_state(tier, "faction", "present")?;
            let index = u64::from(target.record_index());
            if value_at_state(link, "guid", "present")?.as_str()
                != Some(target.guid().to_string().as_str())
                || value_at_state(link, "targetRecordIndex", "present")?.as_u64() != Some(index)
                || link.get("status").and_then(Value::as_str) != Some("present")
                || !factions.contains(&target.record_index())
            {
                return Err("scenario Faction link differs from its original slot".into());
            }
            counts.resolved += 1;
        }
        Some(Original::Error(ValueError::DanglingReference { guid })) => {
            check_unresolved_faction_link(tier, *guid, "dangling")?;
            counts.dangling += 1;
        }
        Some(Original::Error(ValueError::UnexpectedReferenceType { guid, .. })) => {
            check_unresolved_faction_link(tier, *guid, "unexpectedTargetType")?;
        }
        other => {
            value_at_state(tier, "faction", non_present_state(other))?;
        }
    }
    Ok(())
}

fn check_unresolved_faction_link(tier: &Value, guid: Guid, status: &str) -> TestResult {
    let link = value_at_state(tier, "faction", "present")?;
    if value_at_state(link, "guid", "present")?.as_str() != Some(guid.to_string().as_str())
        || link.get("status").and_then(Value::as_str) != Some(status)
    {
        return Err("scenario unresolved Faction link differs from its original slot".into());
    }
    value_at_state(link, "targetRecordIndex", "absent")?;
    Ok(())
}

fn value_at_state<'row>(row: &'row Value, field: &str, state: &str) -> TestResult<&'row Value> {
    let carrier = row.get(field).ok_or("required original field carrier")?;
    carrier_value(carrier, state)
}

fn carrier_value<'row>(carrier: &'row Value, state: &str) -> TestResult<&'row Value> {
    let payload = marker_source_value(carrier)?;
    if carrier.get("state").and_then(Value::as_str) != Some(state) {
        return Err(format!("invalid original carrier for state {state}").into());
    }
    Ok(payload.unwrap_or(&Value::Null))
}

const fn non_present_state(original: Option<&Original<'_>>) -> &'static str {
    match original {
        None => "absent",
        Some(Original::Null) => "null",
        Some(Original::Error(_)) => "unreadable",
        Some(_) => "invalid",
    }
}
