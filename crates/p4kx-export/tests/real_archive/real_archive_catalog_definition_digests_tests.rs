// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::SourceInventory;
use serde_json::Value;

use super::super::wire::RowDigest;
use super::{DefinitionOwner, OrderedRows, StreamedDefinitionDigests, TestResult, fingerprint};

#[test]
fn visited_mission_marker_tables_keep_owner_order_and_reject_source_ids() -> TestResult {
    use p4kx_export::catalog_queries::DatasetAvailability;
    use p4kx_extraction::{ProvenanceMode, SourceUses};
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let markers = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly).freeze()?;
    let mut proof = StreamedDefinitionDigests::new(directory.path(), [DefinitionOwner::Record; 2]);
    for (table, record) in [(0, 7), (1, 13)] {
        proof.prepare_marker_table(table)?;
        let row = json!({"recordIndex":{"state":"present","value":record},"cell":{"state":"present","value":20,"containsEncryptedSource":true}});
        proof.retain_visited_marker_row(table, row, &markers)?;
        proof.record_availability(table, DatasetAvailability::Available)?;
    }
    let leaked =
        json!({"recordIndex":{"state":"present","value":30},"cell":{"sourceUsesRefs":["leaked"]}});
    assert!(
        proof
            .retain_visited_marker_row(1, leaked, &markers)
            .is_err(),
        "an SDK visitor cannot retain a provenance reference"
    );
    assert!(
        matches!(
            proof.observed_availability()?,
            [
                DatasetAvailability::Available,
                DatasetAvailability::Available
            ]
        ),
        "both terminal owner censuses participate"
    );
    let [templates, brokers] = proof.rows.rows.map(OrderedRows::finish);
    let original = |record| json!([{"recordIndex":{"state":"present","value":record},"cell":{"state":"present","value":20,"containsEncryptedSource":true,"sourceSetComplete":true,"sourceUsesRefs":["definition-operand"]}}]);
    assert_eq!(
        templates.deserialize(&original(7))?,
        json!(1),
        "Template marker identity and values"
    );
    assert_eq!(
        brokers.deserialize(&original(13))?,
        json!(1),
        "Broker marker identity and values"
    );
    assert!(
        templates.deserialize(&original(13)).is_err(),
        "a Broker owner cannot satisfy the Template proof"
    );
    Ok(())
}

#[test]
fn world_definition_stream_compares_marker_and_full_tables_independently() -> TestResult {
    use p4kx_export::catalog_queries::DatasetAvailability;
    use p4kx_extraction::{ProvenanceMode, SourceUses};
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let (record, full_inventory) = full_record(directory.path())?;
    let marker_inventory =
        SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly).freeze()?;
    let marker = json!({
        "identity": {"entryIndex": 3},
        "cell": {"value": 11, "containsEncryptedSource": true}
    });
    let mut proof = StreamedDefinitionDigests::new(
        directory.path(),
        [DefinitionOwner::Entry, DefinitionOwner::Record],
    );
    proof.retain(
        0,
        DatasetAvailability::Available,
        std::slice::from_ref(&marker),
        &marker_inventory,
    )?;
    proof.retain(
        1,
        DatasetAvailability::Available,
        std::slice::from_ref(&record),
        &full_inventory,
    )?;
    let retained = proof.rows;
    let [markers, full] = retained.rows.map(OrderedRows::finish);
    assert!(
        !markers.has_full_rows(),
        "marker rows need no original inventory"
    );
    assert!(
        full.has_full_rows(),
        "the neighboring table still needs its exact inventory"
    );
    assert_eq!(
        retained.uses.finish()?.count(),
        1,
        "only the Full table retains source uses"
    );
    assert_eq!(
        retained.sources.finish()?.count(),
        1,
        "only the Full table retains physical sources"
    );
    verify_marker_projection(markers, marker)?;
    verify_full_projection(full, record)
}

fn verify_full_projection(full: RowDigest, mut row: Value) -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    assert_eq!(
        full.deserialize(&json!([&row]))?,
        json!(1),
        "the neighboring table still matches its Full row"
    );
    *row.pointer_mut("/cell/sourceUsesRefs")
        .ok_or("original source uses")? = json!(["different-source"]);
    assert!(
        full.deserialize(&json!([row])).is_err(),
        "Full comparison still checks original uses"
    );
    Ok(())
}

fn full_record(directory: &Path) -> TestResult<(Value, SourceInventory)> {
    use p4kx_extraction::{Archive, SourceUses};
    use p4kx_testkit::{ArchiveBuilder, TestEntry};
    use serde_json::json;

    let path = directory.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("fixture.txt", b"fixture"))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let registry = SourceUses::new();
    let source = registry
        .observe_root_directory_paths(&archive)?
        .ok_or("directory source")?;
    let record = json!({
        "recordIndex": {"state": "present", "value": 7},
        "cell": registry.origin(&[source], true),
    });
    Ok((record, registry.freeze()?))
}

fn verify_marker_projection(markers: RowDigest, mut original: Value) -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let cell = original
        .get_mut("cell")
        .and_then(Value::as_object_mut)
        .ok_or("marker cell")?;
    cell.insert("sourceSetComplete".to_owned(), json!(true));
    cell.insert("sourceUsesRefs".to_owned(), json!(["source-usage"]));
    assert_eq!(
        markers.deserialize(&json!([&original]))?,
        json!(1),
        "the Full row projects to the marker result"
    );
    for (field, new) in [
        ("value", json!(12)),
        ("containsEncryptedSource", json!(false)),
        ("sourceSetComplete", json!("invalid")),
    ] {
        let mut changed = original.clone();
        *changed
            .pointer_mut(&format!("/cell/{field}"))
            .ok_or("canonical test field")? = new;
        assert!(
            markers.deserialize(&json!([changed])).is_err(),
            "unexpected equality of {field}"
        );
    }
    Ok(())
}

#[test]
fn world_definition_stream_rejects_retained_marker_source_references() -> TestResult {
    use p4kx_export::catalog_queries::DatasetAvailability;
    use p4kx_extraction::{ProvenanceMode, SourceUses};
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let mut proof = StreamedDefinitionDigests::new(directory.path(), [DefinitionOwner::Entry]);
    let empty = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly).freeze()?;
    let retained = [json!({"identity": {"entryIndex": 3}, "cell":{"sourceUsesRefs": ["leaked"]}})];
    assert!(
        proof
            .retain(0, DatasetAvailability::Available, &retained, &empty)
            .is_err(),
        "marker tables cannot retain original contributors"
    );
    Ok(())
}

#[test]
fn world_definition_stream_checks_every_row_in_guid_order() -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let original = [
        json!({"recordIndex":{"state":"present","value":7},"cell":{"sourceUsesRefs":["a7"]}}),
        json!({"recordIndex":{"state":"present","value":2},"cell":{"sourceUsesRefs":["a2"]}}),
    ];
    let owner = DefinitionOwner::Record;
    let mut ordered = OrderedRows::with_definition(owner);
    for row in &original {
        ordered.append_encounter_row(owner.key(row)?, fingerprint(row.clone())?)?;
    }
    let expected = ordered.finish();
    let [first, second] = original;
    assert_eq!(
        expected.deserialize(&json!([&first, &second]))?,
        json!(2),
        "the authored order can differ from physical Record index order",
    );
    assert!(
        expected.deserialize(&json!([&second, &first])).is_err(),
        "complete row equality requires the canonical order",
    );
    let changed =
        json!({"recordIndex":{"state":"present","value":7},"cell":{"sourceUsesRefs":["changed"]}});
    assert!(
        expected.deserialize(&json!([changed, &second])).is_err(),
        "the comparison requires the original contributors in every row",
    );
    assert!(
        expected.deserialize(&json!([&first])).is_err(),
        "the comparison rejects a partial canonical table",
    );
    Ok(())
}

#[test]
fn commodity_presentation_stream_matches_the_original_header_use() -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let first = json!({"commodityGuid":{"value":"same","sourceUsesRefs":["first"]}});
    let second = json!({"commodityGuid":{"value":"same","sourceUsesRefs":["second"]}});
    let ambiguous = json!({"commodityGuid":{"value":"same","sourceUsesRefs":["first","second"]}});
    let owner = DefinitionOwner::CommodityPresentation;
    let mut ordered = OrderedRows::with_definition(owner);
    for row in [&first, &second] {
        ordered.append_encounter_row(owner.key(row)?, fingerprint(row.clone())?)?;
    }
    let expected = ordered.finish();
    assert_eq!(
        expected.deserialize(&json!([&first, &second]))?,
        json!(2),
        "nominal duplicates with distinct original headers survive",
    );
    assert!(
        expected.deserialize(&json!([&second, &first])).is_err(),
        "the canonical sequence must preserve the original headers",
    );
    assert!(
        expected.deserialize(&json!([&first, &first])).is_err(),
        "one owner cannot stand in for another with the same GUID",
    );
    assert!(
        owner.key(&ambiguous).is_err(),
        "a presentation requires one direct GUID header use",
    );
    assert!(
        owner
            .key(&json!({"commodityGuid":{"value":"same"}}))
            .is_err(),
        "a GUID value alone cannot identify its physical owner",
    );
    Ok(())
}

#[test]
fn paint_stream_retains_physical_aliases_and_addressed_link_evidence() -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let wire = |header: &str, encrypted: bool| {
        json!({
            "itemGuid":"same-paint-guid",
            "shipGuids":["same-ship-guid"],
            "fieldOrigins":{
                "/itemGuid":{"sourceUsesRefs":[header]},
                "/shipGuids/0":{"containsEncryptedSource":encrypted,"sourceUsesRefs":["ship"]}
            }
        })
    };
    let first = wire("first-header", false);
    let second = wire("second-header", false);
    let owner = DefinitionOwner::Paint;
    let mut ordered = OrderedRows::with_definition(owner);
    for row in [&first, &second] {
        ordered.append_encounter_row(owner.key(row)?, fingerprint(row.clone())?)?;
    }
    let expected = ordered.finish();
    assert_eq!(
        expected.deserialize(&json!([&first, &second]))?,
        json!(2),
        "Paint aliases must remain distinct in encounter order",
    );
    for wrong in [
        json!([&second, &first]),
        json!([&first, &first]),
        json!([&first, wire("second-header", true)]),
    ] {
        assert!(
            expected.deserialize(&wrong).is_err(),
            "a mismatched physical alias or link origin must be rejected",
        );
    }
    assert!(
        owner.key(&json!({"itemGuid":"same-paint-guid"})).is_err(),
        "Paint identity requires the exact addressed header use",
    );
    Ok(())
}

#[test]
fn marker_paint_rows_require_their_original_item_and_ship_headers() -> TestResult {
    use super::{Origins, RetainedOriginClosure};
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let mut proof = StreamedDefinitionDigests::new(directory.path(), [DefinitionOwner::Paint]);
    proof.prepare_marker_table(0)?;
    let full = |item, ship| {
        json!({"itemGuid":"same-item","shipGuids":["same-ship"],"fieldOrigins":{
            "/itemGuid":{"containsEncryptedSource":true,"sourceSetComplete":true,"sourceUsesRefs":[item]},
            "/shipGuids/0":{"containsEncryptedSource":true,"sourceSetComplete":true,"sourceUsesRefs":[ship]},
        }})
    };
    let expected = full("item-guid-header", "ship-guid-header");
    let mut markers = expected.clone();
    super::super::super::project_full_value(&mut markers)?;
    proof.retain_addressed_marker_row(0, markers, "item-guid-header")?;
    let ship_path = "/fieldOrigins/~1shipGuids~10/sourceUsesRefs";
    proof.require_addressed_origin(
        "item-guid-header",
        ship_path.to_owned(),
        "ship-guid-header".to_owned(),
    );
    let [digest] = proof.rows.rows.map(OrderedRows::finish);
    let originals = RetainedOriginClosure::with_expected(Origins::default())
        .with_addressed_origins(proof.addressed_origins);
    let verify = |row| digest.read_with_witness(json!([row]), |full| originals.record_row(full));
    assert_eq!(verify(expected)?, json!(1));
    assert!(verify(full("different-item-header", "ship-guid-header")).is_err());
    assert!(
        verify(full("item-guid-header", "different-ship-header"))
            .is_err_and(|error| error.to_string().contains(ship_path))
    );
    Ok(())
}

#[test]
fn retained_definition_text_requires_contributors_for_a_selected_domain() -> TestResult {
    use p4kx_extraction::SourceUses;
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let mut proof = StreamedDefinitionDigests::new(directory.path(), [DefinitionOwner::Record]);
    let inventory = SourceUses::new().freeze()?;
    let empty = &[] as &[Value];
    proof.retain_texts(empty, empty, &inventory)?;
    let protected = [json!({"id":{"state":"present","value":"authored"}})];
    let Err(error) = proof.retain_texts(empty, &protected, &inventory) else {
        return Err("a selected text domain was accepted without provenance".into());
    };
    assert_eq!(
        error.to_string(),
        "a selected text domain has no contributing source uses",
    );
    Ok(())
}
