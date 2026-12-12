// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{ItemDefinitionSelection, LoadoutOwnerSelection};
use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection, ParsedCatalogQueries,
    ProvenanceMode,
};
use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;
use serde_json::{Value, json};

use super::{UNMOUNTED_PART, UNMOUNTED_PORT, shared_xml_fixture};
use crate::commodity_v3_fixture::TestResult;
use crate::sdk_fixture_languages::NO_LANGUAGES;

#[path = "catalog_loadout_consumer_mining.rs"]
mod mining;

const MOUNTED_ITEM: u32 = 2;
const UNMOUNTED_ITEM: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SlotGeneration {
    ships: Vec<(u32, Value)>,
    parts: Vec<Value>,
    unmounted_port: Value,
}

#[test]
fn markers_shared_session_slots_keep_unmounted_items_and_last_good_cache() -> TestResult {
    let (_folder, archive) = shared_xml_fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    assert_eq!(
        session.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "the consumer uses the default provenance policy"
    );
    let parsed = session.parsed(None)?;
    let mut cache = None;
    let mut parts = Vec::new();
    refresh(&mut cache, &parsed, None, |index| parts.push(index))?;
    assert_eq!(
        parts,
        [MOUNTED_ITEM, UNMOUNTED_ITEM],
        "the part index includes the unattached Item"
    );
    let last_good = cache.clone().ok_or("completed slot generation")?;
    assert_eq!(
        last_good.unmounted_port.pointer("/name/value"),
        Some(&json!(UNMOUNTED_PORT)),
        "the cached part includes its own declared port"
    );
    verify_reference_rows(&parsed, &last_good)?;

    let cancel = CancelToken::new();
    let mut attempted_parts = Vec::new();
    let outcome = refresh(&mut cache, &parsed, Some(&cancel), |index| {
        attempted_parts.push(index);
        cancel.cancel();
    });
    let failure = outcome.expect_err("an interrupted candidate cannot replace the last good one");
    assert!(
        matches!(
            failure.downcast_ref::<CatalogError>(),
            Some(CatalogError::Cancelled)
        ),
        "the final visitor propagates cancellation"
    );
    assert_eq!(
        attempted_parts,
        [MOUNTED_ITEM],
        "the abort comes after staging Ship loadouts and authored ports, before the remaining Item"
    );
    assert_eq!(
        cache.as_ref(),
        Some(&last_good),
        "keep the complete generation"
    );
    Ok(())
}

fn refresh(
    cache: &mut Option<SlotGeneration>,
    parsed: &ParsedCatalogQueries<'_>,
    cancel: Option<&CancelToken>,
    on_part: impl FnMut(u32),
) -> TestResult {
    let ships = resolved_ship_slots(parsed, cancel)?;
    let unmounted_port = declared_unmounted_port(parsed, cancel)?;
    let parts = item_definitions(parsed, cancel, on_part)?;
    *cache = Some(SlotGeneration {
        ships,
        parts,
        unmounted_port,
    });
    Ok(())
}

fn resolved_ship_slots(
    parsed: &ParsedCatalogQueries<'_>,
    cancel: Option<&CancelToken>,
) -> TestResult<Vec<(u32, Value)>> {
    let mut ships = Vec::new();
    let loadouts = parsed.visit_loadout_owners(
        LoadoutOwnerSelection::Ships,
        cancel,
        |snapshot| -> TestResult {
            let row = snapshot.row.as_ref().ok_or("resolved Ship loadout")?;
            let [rack] = row.ports() else {
                return Err("the only fitted Ship equipment is the stock rack".into());
            };
            let [child] = rack.ports() else {
                return Err("the fitted rack owns one nested port".into());
            };
            assert_eq!(
                rack.item_class_name(),
                Some("ACME_Rack"),
                "the stock loadout mounts the rack"
            );
            assert_eq!(
                child.name().value().map(String::as_str),
                Some("nested"),
                "the mounted rack supplies the nested port"
            );
            assert!(
                child.item_guid().is_none(),
                "the nested port has no fitted part"
            );
            marker(rack.source_item_class_name())?;
            assert_eq!(
                snapshot.source_inventory.use_count(),
                0,
                "no Full source inventory"
            );
            ships.push((snapshot.record_index, serde_json::to_value(row)?));
            Ok(())
        },
    )?;
    assert!(loadouts.dependencies_complete, "complete resolver coverage");
    assert_eq!(
        loadouts.coverage,
        CatalogRecordCoverage::default(),
        "both Ship roots were fully observed"
    );
    assert_eq!(loadouts.row_count, 2, "both selected Ships resolved");
    assert!(
        loadouts.missing_record_indices.is_empty(),
        "the Ship visitor omitted no requested owner"
    );
    Ok(ships)
}

fn item_definitions(
    parsed: &ParsedCatalogQueries<'_>,
    cancel: Option<&CancelToken>,
    mut on_part: impl FnMut(u32),
) -> TestResult<Vec<Value>> {
    let mut parts = Vec::new();
    let definitions = parsed.visit_item_definitions(
        ItemDefinitionSelection::Records(CatalogRecordSelection::All),
        cancel,
        |index, snapshot| -> TestResult {
            let [part] = snapshot.rows() else {
                return Err("one Item definition per physical callback".into());
            };
            assert_eq!(
                part.source().record_index().value(),
                Some(&index),
                "the callback binds the physical Item"
            );
            if index == UNMOUNTED_ITEM {
                assert_eq!(
                    part.source().class_name().value(),
                    Some(&UNMOUNTED_PART),
                    "the independent Item keeps its class"
                );
            }
            marker(part.source().class_name())?;
            assert_eq!(
                snapshot.source_inventory().use_count(),
                0,
                "the Item visitor omits the Full source inventory"
            );
            parts.push(serde_json::to_value(part)?);
            on_part(index);
            Ok(())
        },
    )?;
    assert_eq!(
        definitions.coverage(),
        &CatalogRecordCoverage::default(),
        "both Item roots were fully observed"
    );
    assert_eq!(
        definitions.row_count(),
        2,
        "all physical Items supplied a row"
    );
    assert!(
        definitions.missing_record_indices().is_empty(),
        "the Item visitor omitted no requested owner"
    );
    Ok(parts)
}

fn declared_unmounted_port(
    parsed: &ParsedCatalogQueries<'_>,
    cancel: Option<&CancelToken>,
) -> TestResult<Value> {
    let mut unmounted_port = None;
    let summary = parsed.visit_declared_equipment(
        CatalogRecordSelection::RecordIndex(UNMOUNTED_ITEM),
        cancel,
        |snapshot| -> TestResult {
            let [owner] = snapshot.rows() else {
                return Err("one declared equipment owner".into());
            };
            let [container] = owner.port_containers() else {
                return Err("the unmounted Item owns one port container".into());
            };
            assert_eq!(
                container.owner_record_index().value(),
                Some(&UNMOUNTED_ITEM),
                "the declared port belongs to the unmounted physical Item"
            );
            let [slot] = container
                .ports()
                .value()
                .ok_or("declared ports")?
                .as_slice()
            else {
                return Err("the unmounted Item owns one port".into());
            };
            let port = slot.value().ok_or("readable unmounted Item port")?;
            assert_eq!(
                port.name().value(),
                Some(&UNMOUNTED_PORT),
                "the unmounted Item's original port survives selection"
            );
            marker(port.name())?;
            unmounted_port = Some(serde_json::to_value(port)?);
            Ok(())
        },
    )?;
    assert_eq!(
        summary.coverage(),
        &CatalogRecordCoverage::default(),
        "the unmounted Item's port was fully observed"
    );
    assert_eq!(
        summary.owner_count(),
        1,
        "read the standalone Item by its physical Record"
    );
    unmounted_port.ok_or_else(|| "declared port of the unmounted Item".into())
}

fn verify_reference_rows(
    parsed: &ParsedCatalogQueries<'_>,
    generation: &SlotGeneration,
) -> TestResult {
    assert_eq!(
        generation
            .ships
            .iter()
            .map(|(index, _)| *index)
            .collect::<Vec<_>>(),
        [0, 1],
        "Ship visit retains both physical roots in canonical order"
    );
    for (index, visited) in &generation.ships {
        let owner = parsed.read_loadouts(CatalogRecordSelection::RecordIndex(*index), None)?;
        let [expected] = owner.rows.as_slice() else {
            return Err("one independently selected Ship loadout".into());
        };
        assert_eq!(
            visited,
            &serde_json::to_value(expected)?,
            "resolved ports and stock Item"
        );
    }
    let expected =
        parsed.with_item_definitions(CatalogRecordSelection::All, None, |snapshot| {
            snapshot
                .rows()
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()
        })??;
    assert_eq!(
        generation.parts, expected,
        "all physical Item rows match the snapshot"
    );
    Ok(())
}

fn marker<T: Serialize>(cell: &SourcedValue<T>) -> TestResult {
    assert_eq!(
        serde_json::to_value(cell)?,
        json!({
            "state": "present",
            "value": cell.value(),
            "containsEncryptedSource": true,
        }),
        "the Marker SDK value retains the encrypted payload and state"
    );
    Ok(())
}
