// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{DataForge, DataForgeEntry, Record, TreeBuilder, Value as Original};
use serde::Serialize;
use serde_json::Value;

use crate::catalog_v3_consumer::source_values::marker_source_value;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_faction_relationship_tests.rs"]
mod relationship_tests;
#[path = "real_archive_faction_relationships.rs"]
mod relationships;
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
struct FactionEvidence {
    indices: BTreeSet<u32>,
    relationships: relationships::Counts,
}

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
                verify_scenarios(&forge, &snapshot.rows, &factions.indices)
            })??;
        if counts.resolved == 0 {
            return Err("the configured Build has no verified incoming Faction reference".into());
        }
        print_line(&format!(
            "Faction source oracle (MarkersOnly): {} physical Factions, {} ScenarioProgress Records, {} authored tier slots, {} resolved and {} dangling Faction references, {} ally slots, {} enemy slots, {} friendly-fire slots, {} resolved and {} dangling reputation links",
            factions.indices.len(),
            counts.records,
            counts.slots,
            counts.resolved,
            counts.dangling,
            factions.relationships.allies,
            factions.relationships.enemies,
            factions.relationships.overrides,
            factions.relationships.reputations,
            factions.relationships.dangling_reputations,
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

fn verify_factions(forge: &DataForge<'_>, rows: &[impl Serialize]) -> TestResult<FactionEvidence> {
    let expected = record_indices(forge, Kind::Factions)?;
    if expected.is_empty() {
        return Err("the configured Build has no original Faction Records".into());
    }
    let mut evidence = FactionEvidence::default();
    let mut order = Vec::new();
    let mut trees = TreeBuilder::new();
    for row in rows {
        let row = serde_json::to_value(row)?;
        let index = record_index(&row)?;
        if !evidence.indices.insert(index) || !expected.contains(&index) {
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
        relationships::verify(&row, &tree, &mut evidence.relationships)?;
    }
    assert_eq!(
        evidence.indices, expected,
        "the query accounts for the exact physical Faction family"
    );
    assert!(
        order.is_sorted(),
        "GUID and physical ordinal define Faction order"
    );
    Ok(evidence)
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
    let matches = match original {
        Some(Original::Bool(value)) => {
            value_at_state(row, field, "present")?.as_bool() == Some(*value)
        }
        Some(Original::Enum(value)) => {
            value_at_state(row, field, "present")?.as_str() == Some(*value)
        }
        other => {
            value_at_state(row, field, non_present_state(other))?;
            return Ok(());
        }
    };
    if !matches {
        return Err(format!("Faction scalar {field} differs from its original value").into());
    }
    Ok(())
}

fn check_ordered(
    row: &Value,
    field: &str,
    original: Option<&Original<'_>>,
    mut check: impl FnMut(&Value, &Original<'_>) -> TestResult,
) -> TestResult<usize> {
    let Some(Original::Array(originals)) = original else {
        value_at_state(row, field, non_present_state(original))?;
        return Ok(0);
    };
    let slots = value_at_state(row, field, "present")?
        .as_array()
        .ok_or("expected an ordered array")?;
    if slots.len() != originals.len() {
        return Err(format!("{field} cardinality differs from the original").into());
    }
    for (slot, source) in slots.iter().zip(originals.iter()) {
        check(slot, source)?;
    }
    Ok(slots.len())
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
        counts.slots += check_ordered(
            &row,
            "factionRewardTiers",
            tree.field("factionRewardTiers"),
            |tier, original| {
                let Original::Struct(original) = original else {
                    carrier_value(tier, non_present_state(Some(original)))?;
                    return Ok(());
                };
                let payload = carrier_value(tier, "present")?;
                let link = payload.get("faction").ok_or("scenario Faction carrier")?;
                match relationships::check_reference(link, original.field("faction"))? {
                    relationships::Target::Resolved(index) => {
                        if !factions.contains(&index) {
                            return Err(
                                "scenario target is outside the physical Faction census".into()
                            );
                        }
                        counts.resolved += 1;
                    }
                    relationships::Target::Dangling => counts.dangling += 1,
                    relationships::Target::Other => {}
                }
                Ok(())
            },
        )?;
    }
    if !remaining.is_empty() {
        return Err("query omitted an original ScenarioProgress Record".into());
    }
    Ok(counts)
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
