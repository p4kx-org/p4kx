// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::de::DeserializeSeed;
use serde_json::Value;

use super::super::{TestResult, check_row_array_count};
use super::{ComparedRows, Projection, RowSelection};

#[test]
fn row_stream_reports_only_counts_and_structural_mismatches() -> TestResult {
    use serde_json::json;

    let expected = [json!({"amount": 3}), json!({"amount": 7})];
    let seed = ComparedRows::table("/synthetic", &expected, RowSelection::All);
    let accepted = r#"[{"amount":3},{"amount":7}]"#;
    let mut decoder = serde_json::Deserializer::from_str(accepted);
    assert_eq!(
        seed.deserialize(&mut decoder)?,
        json!(2),
        "complete input yields its verified row count"
    );
    decoder.end()?;
    for invalid in [
        r#"[{"amount":3}]"#,
        r#"[{"amount":7},{"amount":3}]"#,
        r#"[{"amount":3},{"amount":7},{"amount":8}]"#,
        r#"[{"amount":3},{"amount":19}]"#,
    ] {
        let mut decoder = serde_json::Deserializer::from_str(invalid);
        assert!(
            seed.deserialize(&mut decoder).is_err(),
            "shape, count and exact original row order are all checked"
        );
    }
    Ok(())
}

#[test]
fn mixed_table_capture_preserves_selected_physical_ship_rows() -> TestResult {
    use serde_json::json;

    use crate::catalog_capture::CatalogCapture;

    let row = |ship, part| {
        json!({
            "shipRecordIndex": {"state": "present", "value": ship},
            "shipGuid": "same-nominal-guid",
            "part": part,
        })
    };
    let first = row(10, "first");
    let second = row(10, "second");
    let unrelated = row(20, "other physical owner");
    let expected = [first.clone(), second.clone()];
    let whole = [json!({"kind": "armor"})];
    let selected = ComparedRows::table("/flight", &expected, RowSelection::PhysicalShip(10));

    let mut capture = CatalogCapture::default();
    capture.project("/flight/rows", Projection::Rows(selected));
    capture.project(
        "/armor/rows",
        Projection::Rows(ComparedRows::table("/armor", &whole, RowSelection::All)),
    );
    let input = json!({
        "flight": {"rows": [unrelated, first, unrelated, second]},
        "armor": {"rows": whole},
    })
    .to_string();
    let captured = capture.read(input.as_bytes())?;
    assert_eq!(captured.pointer("/flight/rows"), Some(&json!(2)));
    assert_eq!(captured.pointer("/armor/rows"), Some(&json!(1)));

    for (invalid, reason) in [
        (
            json!([first, unrelated, second, first]),
            "extra compared row",
        ),
        (json!([unrelated, first, unrelated]), "missing compared row"),
        (json!([second, unrelated, first]), "/flight/rows/0/part"),
        (
            json!([first, second, {"shipRecordIndex": {"state": "present", "value": "20"}}]),
            "no physical Ship",
        ),
        (
            json!([first, second, {"shipRecordIndex": {"state": "unavailable", "value": 20}}]),
            "no present Ship identity",
        ),
    ] {
        let input = invalid.to_string();
        let error = selected
            .deserialize(&mut serde_json::Deserializer::from_str(&input))
            .expect_err("an invalid physical row sequence must be refused");
        assert!(error.to_string().contains(reason), "{reason}: {error}");
    }
    Ok(())
}

#[test]
fn bare_array_capture_requires_every_ordered_row_at_the_actual_member() -> TestResult {
    use serde_json::json;

    use crate::catalog_capture::CatalogCapture;

    const PATH: &str = "/shipStoreSlugs";
    let expected = [
        json!({"slug": "a", "retired": false}),
        json!({"slug": "b", "retired": true}),
    ];
    let mut capture = CatalogCapture::default();
    capture.project(
        PATH,
        Projection::Rows(ComparedRows::bare_array(PATH, &expected, RowSelection::All)),
    );

    let value = capture.read(
        br#"{"shipStoreSlugs":[{"slug":"a","retired":false},{"slug":"b","retired":true}]}"#
            .as_slice(),
    )?;
    check_row_array_count(&value, PATH, expected.len())?;

    let missing_member = capture.read(br#"{"other":[]}"#.as_slice())?;
    assert!(
        check_row_array_count(&missing_member, PATH, expected.len()).is_err(),
        "an absent array cannot be reported as an exact match"
    );
    for (source, position) in [
        (
            r#"{"shipStoreSlugs":[{"slug":"b","retired":true},{"slug":"a","retired":false}]}"#,
            "/shipStoreSlugs/0",
        ),
        (
            r#"{"shipStoreSlugs":[{"slug":"a","retired":false}]}"#,
            "/shipStoreSlugs/1",
        ),
        (
            r#"{"shipStoreSlugs":[{"slug":"a","retired":false},{"slug":"b","retired":true},{"slug":"c","retired":true}]}"#,
            "/shipStoreSlugs/2",
        ),
        (
            r#"{"shipStoreSlugs":[{"slug":"a","retired":true},{"slug":"b","retired":true}]}"#,
            "/shipStoreSlugs/0",
        ),
    ] {
        let error = capture
            .read(source.as_bytes())
            .expect_err("an incomplete or different array");
        assert!(
            error.to_string().contains(position),
            "the rejection reports the structural bare-array position"
        );
    }
    assert!(
        capture
            .read(br#"{"shipStoreSlugs":{"rows":[]}}"#.as_slice())
            .is_err(),
        "a wrapped table cannot substitute for the bare array"
    );
    Ok(())
}

#[test]
fn marker_comparison_preserves_data_and_refuses_malformed_full_origins() -> TestResult {
    use p4kx_extraction::ProvenanceMode;
    use serde_json::json;

    let full = json!([{
        "data": [
            {"value": "texture", "containsEncryptedSource": true, "sourceSetComplete": true, "sourceUsesRefs": ["use1"]},
            {"value": 7, "containsEncryptedSource": false, "sourceSetComplete": true, "sourceUsesRefs": []},
            {"value": null, "containsEncryptedSource": null, "sourceSetComplete": false, "sourceUsesRefs": []}
        ],
        "custom": {"sourceSetComplete": "authored"}
    }]);
    let sdk = json!([{
        "data": [
            {"value": "texture", "containsEncryptedSource": true},
            {"value": 7, "containsEncryptedSource": false},
            {"value": null, "containsEncryptedSource": null}
        ],
        "custom": {"sourceSetComplete": "authored"}
    }]);
    let expected = sdk.as_array().ok_or("SDK rows")?;
    let exact = ComparedRows::bare_array("/documents", expected, RowSelection::All);
    let markers = exact.with_provenance_mode(ProvenanceMode::MarkersOnly);
    assert_eq!(markers.deserialize(&full)?, json!(1));
    assert!(exact.deserialize(&full).is_err());
    assert!(markers.deserialize(&sdk).is_err());
    let leaked = full.as_array().ok_or("Full rows")?;
    assert!(
        ComparedRows::table("/dataset", leaked, RowSelection::All)
            .with_provenance_mode(ProvenanceMode::MarkersOnly)
            .deserialize(&full)
            .is_err()
    );

    for (path, new) in [
        ("/0/data/0/sourceUsesRefs", json!(["use1", "use1"])),
        ("/0/data/0/sourceUsesRefs", json!([])),
        ("/0/data/0/sourceSetComplete", json!(1)),
        ("/0/data/0/containsEncryptedSource", json!(false)),
        ("/0/data/1/value", json!(8)),
        ("/0/custom/sourceSetComplete", json!("different")),
    ] {
        let mut changed = full.clone();
        *changed.pointer_mut(path).ok_or("fixture member")? = new;
        assert!(markers.deserialize(&changed).is_err(), "{path}");
    }
    let mut missing = sdk.clone();
    missing[0]["data"][0]
        .as_object_mut()
        .ok_or("SDK object")?
        .remove("containsEncryptedSource");
    let missing = missing.as_array().ok_or("SDK rows")?;
    assert!(
        ComparedRows::bare_array("/documents", missing, RowSelection::All)
            .with_provenance_mode(ProvenanceMode::MarkersOnly)
            .deserialize(&full)
            .is_err()
    );
    Ok(())
}

#[test]
fn incomplete_catalog_header_fails_before_the_bulk_payload() -> TestResult {
    use p4kx_export::Kind;
    use serde_json::{Map, json};

    use crate::catalog_capture::CatalogCapture;
    use crate::real_archive_catalog_size::replay::bindings::catalog_selection_names;

    let omitted = Kind::SubsumptionEvents.name();
    let completeness: Map<String, Value> = catalog_selection_names()
        .filter(|name| *name != omitted)
        .map(|name| (name.to_owned(), json!({"status": "complete"})))
        .collect();
    let header = serde_json::to_string(&completeness)?;
    let input = format!(r#"{{"completeness":{header},"definitions":@}}"#);
    let mut capture = CatalogCapture::default();
    capture.project("/completeness", Projection::CompleteSelection);
    capture.keep("/definitions");
    let error = capture
        .read(input.as_bytes())
        .expect_err("ineligible header must fail before decoding the bulk payload");
    assert!(
        error.to_string().contains(&format!("missing: {omitted})")),
        "{error}"
    );
    Ok(())
}

#[test]
fn scoped_starmap_stream_checks_selected_aliases_and_marker_order() -> TestResult {
    use serde_json::json;

    let row = |index, position, encrypted| {
        json!({
            "objectRecordIndex": {"state": "present", "value": index},
            "objectGuid": "duplicate-nominal-guid",
            "position": {
                "state": "present",
                "value": position,
                "containsEncryptedSource": encrypted,
                "sourceSetComplete": true,
                "sourceUsesRefs": ["fixture-position"],
            },
        })
    };
    let first = row(7, [1, 2, 3], false);
    let second = row(9, [4, 5, 6], true);
    let unselected = row(5, [7, 8, 9], false);
    let mut expected = [first.clone(), second.clone()];
    for item in &mut expected {
        super::super::project_full_value(item)?;
    }
    let seed = ComparedRows::table(
        "/placements/starmapPlacements",
        &expected,
        RowSelection::StarmapPlacementRecords([7, 9]),
    )
    .with_provenance_mode(p4kx_extraction::ProvenanceMode::MarkersOnly);
    let compare =
        |rows: Value| seed.deserialize(&mut serde_json::Deserializer::from_str(&rows.to_string()));
    assert_eq!(
        compare(json!([unselected, first, second]))?,
        json!(2),
        "only the nominated physical aliases contribute to the scoped count",
    );
    for invalid in [
        json!([first, second, first]),
        json!([first, unselected]),
        json!([second, first]),
        json!([first, row(9, [4, 5, 6], false)]),
        json!([first, second, {"objectRecordIndex":{"state":"absent","value":5}}]),
    ] {
        assert!(
            compare(invalid).is_err(),
            "a duplicate, missing, reordered, changed or invalid physical row must be rejected"
        );
    }
    Ok(())
}
