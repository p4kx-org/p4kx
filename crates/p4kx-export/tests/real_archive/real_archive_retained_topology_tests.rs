// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::ProvenanceMode;
use serde_json::{Value, json};

use super::super::super::compare_rows::{ComparedRows, RowSelection};
use super::super::super::project_full_value;
use super::{
    OrderedRows, Projection, RetainedOriginClosure, RowDigest, StreamedRowPaths, TestResult,
    fingerprint,
};
use crate::catalog_capture::CatalogCapture;

const NODES: &str = "/placements/resourceNetworkNodes";
const ROOMS: &str = "/placements/roomAssociationBindings";
const LINKS: &str = "/placements/resourceNetworkLinkBindings";

fn physical_port() -> Value {
    json!({"ownerRecordIndex":5,"componentOrdinal":1,"portOrdinal":3})
}

fn node() -> Value {
    json!({
        "position":{"loadoutRecordIndex":8,"portOrdinals":[2,4]},
        "originalPort":physical_port(),
        "attachedItem":null, "vehicleBoundary":null,
        "resourceComponents":[], "fuseEvidence":"unestablished"
    })
}

fn candidate() -> Value {
    json!({"loadoutPortOrdinal":4,"physicalPort":physical_port()})
}

fn binding() -> Value {
    json!({
        "context":{"loadoutRecordIndex":8,"portOrdinals":[2]},
        "port":{
            "state":"present","value":{"state":"resolved","candidate":candidate()},
            "containsEncryptedSource":false,"sourceSetComplete":true,"sourceUsesRefs":["field"]
        }
    })
}

fn digest(row: Value) -> TestResult<RowDigest> {
    let mut rows = OrderedRows::in_wire_order();
    rows.use_marker_projection()?;
    rows.append_row(fingerprint(row)?)?;
    Ok(rows.finish())
}

fn compare(
    node: &Value,
    expected_node: &Value,
    path: &str,
    binding: &Value,
    scoped: bool,
) -> TestResult<(usize, usize)> {
    let mut marker = binding.clone();
    project_full_value(&mut marker)?;
    let expected = std::slice::from_ref(expected_node);
    let bindings = std::slice::from_ref(&marker);
    let paths = StreamedRowPaths::Tables([NODES, path]);
    let states = [DatasetAvailability::Available; 2];
    let rows = [digest(expected_node.clone())?, digest(marker.clone())?];
    let origins = RetainedOriginClosure::default();
    let mut capture = CatalogCapture::default();
    if scoped {
        for (table, selected, selection) in [
            (path, bindings, RowSelection::BindingRoot(8)),
            (NODES, expected, RowSelection::NetworkRoot(8)),
        ] {
            let projection = ComparedRows::table(table, selected, selection)
                .with_provenance_mode(ProvenanceMode::MarkersOnly)
                .with_retained_origins(Some(&origins));
            capture.project(&format!("{table}/rows"), Projection::Rows(projection));
        }
    } else {
        paths.project_retained(&mut capture, &states, &rows, &origins)?;
    }
    origins.project(&mut capture);
    let name = path.strip_prefix("/placements/").ok_or("placement table")?;
    let document = json!({
        "placements":{
            "resourceNetworkNodes":{"availability":"available","rows":[node]},
            (name):{"availability":"available","rows":[binding]}
        },
        "provenance":{
            "sources":[{"id":"entry","ancestors":[]}],
            "uses":[{"id":"field","source":"entry"}]
        }
    });
    let observed = capture.read(serde_json::to_vec(&document)?.as_slice())?;
    if !scoped {
        paths.verify(&observed, &states, &rows)?;
    }
    origins.finish(&observed, || Err("unexpected inventory replay".into()))
}

#[test]
fn sourced_room_or_link_candidates_witness_empty_ports() -> TestResult {
    let room = binding();
    for scoped in [true, false] {
        assert_eq!(compare(&node(), &node(), ROOMS, &room, scoped)?, (1, 1));
        for state in ["ambiguous", "unavailable"] {
            let mut link = json!({
                "context":room["context"],"port1":room["port"],"port2":room["port"]
            });
            link["port1"]["value"] = json!({"state":"missing"});
            link["port2"]["value"] = json!({"state":state,"candidates":[candidate()]});
            assert_eq!(compare(&node(), &node(), LINKS, &link, scoped)?, (1, 1));
        }
    }
    let mut empty = node();
    let mut room = binding();
    empty["position"] = json!({"loadoutRecordIndex":116_886,"portOrdinals":[38]});
    empty["originalPort"] = Value::Null;
    room["context"] = json!({"loadoutRecordIndex":116_886,"portOrdinals":[]});
    room["port"]["value"]["candidate"] = json!({"loadoutPortOrdinal":38,"physicalPort":null});
    assert_eq!(compare(&empty, &empty, ROOMS, &room, false)?, (1, 1));
    Ok(())
}

#[test]
fn empty_ports_require_the_same_sourced_placement() -> TestResult {
    for (path, wrong) in [
        ("/context/loadoutRecordIndex", json!(9)),
        ("/context/portOrdinals", json!([3])),
        ("/port/value/candidate/loadoutPortOrdinal", json!(5)),
        ("/port/value/candidate/loadoutPortOrdinal", Value::Null),
        (
            "/port/value/candidate/physicalPort/componentOrdinal",
            json!(7),
        ),
        ("/port/value/state", json!("unplaced")),
        ("/port/sourceUsesRefs", json!([])),
        ("/port/sourceUsesRefs", json!(["unknown"])),
    ] {
        let mut room = binding();
        room["other"] = room["port"].clone();
        *room.pointer_mut(path).ok_or("fixture path")? = wrong;
        assert!(
            compare(&node(), &node(), ROOMS, &room, false).is_err(),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn only_exact_control_rows_use_binding_evidence() {
    for (key, wrong) in [
        ("attachedItem", json!({})),
        ("vehicleBoundary", json!(false)),
        ("resourceComponents", json!([{}])),
        ("fuseEvidence", json!("unknown")),
        ("extra", Value::Null),
        (
            "position",
            json!({"loadoutRecordIndex":8,"portOrdinals":[]}),
        ),
    ] {
        let mut altered = node();
        altered[key] = wrong;
        assert!(
            compare(&altered, &altered, ROOMS, &binding(), false).is_err(),
            "{key}"
        );
    }
    let mut absent = node();
    if let Value::Object(fields) = &mut absent {
        fields.remove("vehicleBoundary");
    }
    assert!(
        compare(&absent, &absent, ROOMS, &binding(), false).is_err(),
        "missing required field"
    );
    assert!(
        RetainedOriginClosure::default()
            .record_row(&node())
            .is_err(),
        "unscoped row"
    );
    assert!(
        compare(&node(), &json!({}), ROOMS, &binding(), false).is_err(),
        "marker digest"
    );
}
