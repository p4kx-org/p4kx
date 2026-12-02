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
