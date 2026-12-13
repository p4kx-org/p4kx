// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;

use p4kx_export::catalog_queries::equipment::{ItemSnapshot, with_items};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogOptions, build_catalog};
use p4kx_extraction::{Archive, CancelToken, Filter};
use serde_json::{Value, json};

use crate::catalog_variants::decision_reader::variant_cell;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::{assert_marker_inventory, marker_payload};
use crate::variants_fixture::item_rank as fixture;

#[test]
fn filtered_mission_item_keeps_the_player_variant_base_outside_output() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    let full = normal(&archive, None)?;
    let expected_base = json!(common::guid(fixture::BASE_GUID));
    check_full_group(&full, &expected_base)?;

    let filter = Filter::new(fixture::SELECTED_FILTER);
    let filtered = normal(&archive, Some(&filter))?;
    let [selected] = proof::rows(&filtered, "/items")? else {
        return Err("the Normal filter must emit one original Item".into());
    };
    assert_eq!(
        proof::at(selected, "/recordIndex/value")?,
        &json!(fixture::SELECTED_RECORD_INDEX),
        "the filtered row is the same physical mission Item"
    );
    assert_eq!(
        proof::at(selected, "/playability/value")?,
        &json!("mission"),
        "the selected row retains its original non-player ranking"
    );
    assert_player_base(selected, &expected_base)?;
    proof::closure(&filtered)?;
    check_sdk(&archive, &filter, &full, &filtered, selected)
}

fn check_sdk(
    archive: &Archive,
    filter: &Filter,
    full: &Value,
    filtered: &Value,
    filtered_row: &Value,
) -> TestResult {
    check_full_scoped(full, filtered, filtered_row)?;
    let options = CatalogOptions {
        filter: Some(filter),
        ..common::options()
    };
    let encoded = build_catalog(archive, &options)?;
    let markers = marker_payload(encoded.json())?;
    let [expected] = proof::rows(&markers, "/items")? else {
        return Err("one expected marker Item".into());
    };
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?.with_items(
        CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX),
        None,
        |snapshot| {
            check_sdk_scope(&snapshot);
            let [row] = snapshot.rows() else {
                return Err("one selected physical Item SDK row".into());
            };
            let target = row.variant_of().value().ok_or("physical variant winner")?;
            let guid = target.guid();
            assert_eq!(
                target.target_record_index().value(),
                Some(&fixture::BASE_RECORD_INDEX),
                "the selected variant points to the exact winning alias"
            );
            for origin in [
                row.variant_of().origin(),
                target.target_record_index().origin(),
                guid.origin(),
            ] {
                assert_eq!(
                    origin.contains_encrypted_source(),
                    Some(true),
                    "original DCB marker"
                );
                assert_eq!(
                    origin.source_uses_refs(),
                    [],
                    "the SDK delivers no source uses"
                );
            }
            assert_eq!(
                &serde_json::to_value(row)?,
                expected,
                "canonical marker Item"
            );
            Ok(())
        },
    )?
}

fn check_full_scoped(full: &Value, filtered: &Value, filtered_row: &Value) -> TestResult {
    let full_row = at_record(proof::rows(full, "/items")?, fixture::SELECTED_RECORD_INDEX)?;
    assert_eq!(
        proof::with_origins(filtered_row.clone(), filtered)?,
        proof::with_origins(full_row.clone(), full)?,
        "filtering the producer preserves the entire physical decision"
    );
    let id = fixture::OTHER_PLAYER_RECORD_INDEX;
    let filtered_set = catalog_set(filtered, id)?;
    assert_eq!(
        proof::with_origins(filtered_set.clone(), filtered)?,
        proof::with_origins(catalog_set(full, id)?.clone(), full)?,
        "the filtered producer retains the original cohort proof"
    );
    let decision = proof::at(filtered_row, "/variantOf")?;
    assert_eq!(
        decision.get("sourceUseSetRef"),
        Some(&json!(id)),
        "physical cohort anchor"
    );
    let target_index = proof::at(decision, "/value/targetRecordIndex")?;
    let target_guid = proof::at(decision, "/value/guid")?;
    for cell in [filtered_set, target_index, target_guid] {
        let uses = proof::uses(filtered, cell)?;
        assert_ne!(
            uses,
            [] as [&Value; 0],
            "the physical operands remain reachable"
        );
        for used in uses {
            assert_eq!(
                used.get("scope"),
                Some(&json!("payload")),
                "DCB payload scope"
            );
            assert_eq!(
                used.get("effectiveEncryption"),
                Some(&json!("encrypted")),
                "original encryption"
            );
            let source = proof::source(filtered, used)?;
            assert!(
                source
                    .pointer("/path/value")
                    .and_then(Value::as_str)
                    .is_some_and(|path| path.eq_ignore_ascii_case("Data\\Game2.dcb")),
                "the operand closes to the original Archive DCB"
            );
        }
    }
    assert!(
        proof::uses(filtered, target_index)?.iter().any(|used| {
            used.pointer("/location/namespace") == Some(&json!("dataforgeRecordHeader"))
                && used.pointer("/location/indices")
                    == Some(&json!([fixture::BASE_RECORD_INDEX.to_string()]))
                && used.pointer("/location/field") == Some(&json!("recordIndex"))
        }),
        "the target index cites its exact physical original header"
    );
    Ok(())
}

fn catalog_set(catalog: &Value, id: u32) -> TestResult<&Value> {
    proof::rows(catalog, "/provenance/variantSourceUseSets")?
        .iter()
        .find(|set| set.get("id").and_then(Value::as_u64) == Some(u64::from(id)))
        .ok_or_else(|| "exact shared group proof missing in Catalog".into())
}

fn check_sdk_scope(snapshot: &ItemSnapshot<'_>) {
    assert!(
        matches!(snapshot.availability(), DatasetAvailability::Available),
        "the Item family contains the selected physical source"
    );
    assert!(
        snapshot.coverage().unreadable_headers.is_empty()
            && snapshot.coverage().unreadable_bodies.is_empty()
            && snapshot.coverage().incomplete_fields.is_empty(),
        "the selected owner and its variant decision are fully observed"
    );
    assert!(
        snapshot.requested_languages().is_empty()
            && snapshot.available_languages().is_empty()
            && snapshot.public_names().is_empty()
            && snapshot.game_texts().is_empty(),
        "the Item rank query opens no presentation language or text dataset"
    );
    assert_marker_inventory(snapshot.source_inventory());
}

#[test]
fn cancelled_item_root_query_never_delivers_a_row() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let called = Cell::new(false);
    let result = with_items(
        &archive,
        CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX),
        Some(&cancel),
        |_| called.set(true),
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "pre-cancel is reported"
    );
    assert!(
        !called.get(),
        "a cancelled query does not enter the consumer callback"
    );
    Ok(())
}

fn normal(archive: &Archive, filter: Option<&Filter>) -> TestResult<Value> {
    let options = CatalogOptions {
        filter,
        ..common::options()
    };
    let built = build_catalog(archive, options.with_full_provenance())?;
    Ok(serde_json::from_slice(built.json())?)
}

fn check_full_group(catalog: &Value, expected_base: &Value) -> TestResult {
    let rows = proof::rows(catalog, "/items")?;
    assert_eq!(
        rows.len(),
        5,
        "the fixture retains every physical candidate"
    );
    let selected = at_record(rows, fixture::SELECTED_RECORD_INDEX)?;
    let player = at_record(rows, fixture::BASE_RECORD_INDEX)?;
    let tied_alias = at_record(rows, fixture::EQUAL_RANK_RECORD_INDEX)?;
    let other_player = at_record(rows, fixture::OTHER_PLAYER_RECORD_INDEX)?;
    let wrong_key_alias = at_record(rows, fixture::WRONG_KEY_RECORD_INDEX)?;
    check_full_set(
        catalog,
        [player, tied_alias, other_player, selected],
        wrong_key_alias,
    )?;
    for alias in [player, tied_alias, wrong_key_alias] {
        assert_eq!(
            proof::at(alias, "/guid/value")?,
            expected_base,
            "the physical alias has the nominated common GUID"
        );
        let absent = variant_cell(alias, "absent")?;
        assert_eq!(
            absent.get("sourceSetComplete").and_then(Value::as_bool),
            Some(true),
            "the known physical aliases do not link to their own GUID"
        );
    }
    assert_eq!(
        proof::at(player, "/className/value")?,
        proof::at(tied_alias, "/className/value")?,
        "the two group-member aliases have the same lexical rank"
    );
    assert_eq!(
        proof::at(player, "/playability/value")?,
        &json!("player"),
        "the authored purchase key establishes player rank"
    );
    assert_player_base(other_player, expected_base)?;
    assert_player_base(selected, expected_base)?;
    proof::closure(catalog)
}

fn check_full_set(catalog: &Value, matching: [&Value; 4], distinct: &Value) -> TestResult {
    let [set] = proof::rows(catalog, "/provenance/variantSourceUseSets")? else {
        return Err("one shared set for the four physical cohort members".into());
    };
    let anchor = json!(fixture::OTHER_PLAYER_RECORD_INDEX);
    assert_eq!(
        proof::at(set, "/id")?,
        &anchor,
        "the smallest comparable physical Record anchors the set"
    );
    assert_eq!(
        proof::at(distinct, "/variantOf/sourceUseSetRef")?,
        &Value::Null,
        "the physical alias with a distinct key uses its own complete proof"
    );
    let shared = proof::rows(set, "/sourceUsesRefs")?;
    for row in matching {
        assert_eq!(
            proof::at(row, "/variantOf/sourceUseSetRef")?,
            &anchor,
            "each emitted matching row references the same physical set"
        );
        let local = proof::rows(row, "/variantOf/sourceUsesRefs")?;
        assert!(
            local.len() < shared.len() && local.iter().all(|reference| !shared.contains(reference)),
            "the row retains only local references outside the pooled set"
        );
    }
    Ok(())
}

fn assert_player_base(row: &Value, expected_guid: &Value) -> TestResult {
    let decision = variant_cell(row, "present")?;
    assert_eq!(
        decision.get("sourceSetComplete").and_then(Value::as_bool),
        Some(true),
        "the winner is proven against the unfiltered Item candidates"
    );
    assert_eq!(
        decision
            .get("containsEncryptedSource")
            .and_then(Value::as_bool),
        Some(true),
        "the selected variant decision retains its encrypted DataForge contributor"
    );
    let target = proof::at(decision, "/value")?;
    proof::present(target, "guid", expected_guid, Some(true))?;
    proof::present(
        target,
        "targetRecordIndex",
        &json!(fixture::BASE_RECORD_INDEX),
        Some(true),
    )?;
    Ok(())
}

fn at_record(rows: &[Value], physical_index: u32) -> TestResult<&Value> {
    rows.iter()
        .find(|row| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64)
                == Some(u64::from(physical_index))
        })
        .ok_or_else(|| format!("missing fixture Record {physical_index}").into())
}
