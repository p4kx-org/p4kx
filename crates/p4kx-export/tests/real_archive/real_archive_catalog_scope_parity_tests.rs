// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::ProvenanceMode;
use serde::Serializer as _;
use serde::ser::SerializeMap as _;
use serde_json::{Value, json};

use super::super::compare_rows::{ComparedRows, Projection, RowSelection};
use super::super::selected_origins::SelectedOrigins;
use super::super::{
    Origins, SOURCES, ScopedTextProof, Table, TestResult, USES, check_row_array_count, check_table,
};
use super::{RetainedOriginClosure, SupplementalScope, project_rows};
use crate::catalog_capture::CatalogCapture;
use crate::real_archive_mining_sdk_parity::MiningRows;

const TURRET: &str = "/configurations/turretHealth";
const PROFILES: &str = "/configurations/clientProfileSettings/documents";

#[test]
fn empty_marker_table_requires_available_explicit_empty_full_rows() -> TestResult {
    let path = "/projections/crafterHosts";
    let tables = [Table::complete_marker_rows(
        DatasetAvailability::Available,
        Vec::new(),
    )?];
    let compare = |input: &str| -> TestResult {
        let retained = RetainedOriginClosure::default();
        let mut capture = CatalogCapture::default();
        project_rows(
            &mut capture,
            [path],
            &tables,
            &[],
            ProvenanceMode::MarkersOnly,
            Some(&retained),
        );
        let selected = capture.read(input.as_bytes())?;
        check_table(&selected, path, &tables[0])
    };
    compare(r#"{"projections":{"crafterHosts":{"availability":"available","rows":[]}}}"#)?;
    for invalid in [
        r#"{"projections":{}}"#,
        r#"{"projections":{"crafterHosts":{"rows":[]}}}"#,
        r#"{"projections":{"crafterHosts":{"availability":"absent","rows":[]}}}"#,
        r#"{"projections":{"crafterHosts":{"availability":"unavailable","rows":[]}}}"#,
        r#"{"projections":{"crafterHosts":{"availability":"available"}}}"#,
        r#"{"projections":{"crafterHosts":{"availability":"available","rows":null}}}"#,
        r#"{"projections":{"crafterHosts":{"availability":"available","rows":0}}}"#,
        r#"{"projections":{"crafterHosts":{"availability":"available","rows":[{}]}}}"#,
    ] {
        assert!(compare(invalid).is_err(), "accepted {invalid}");
    }
    Ok(())
}

#[test]
fn marker_table_and_independent_full_table_verify_both_origin_inventories() -> TestResult {
    let mut full = mixed_full_catalog();
    full["independent"] = json!({"availability":"available","rows":[full["array"][0]]});
    let independent_use = full["provenance"]["uses"][1].clone();
    let independent_source = full["provenance"]["sources"][1].clone();
    let tables = [
        Table::from_wire(
            DatasetAvailability::Available,
            vec![json!({"state":"present","value":7,"containsEncryptedSource":true})],
            RowSelection::All,
            ProvenanceMode::MarkersOnly,
        )?,
        Table::from_wire(
            DatasetAvailability::Available,
            vec![full["independent"]["rows"][0].clone()],
            RowSelection::All,
            ProvenanceMode::Full,
        )?,
    ];
    let paths = ["/table", "/independent"];
    let compare = |catalog: &Value| -> TestResult<(usize, usize)> {
        let independent = Origins {
            uses: std::iter::once(("array-use".to_owned(), independent_use.clone())).collect(),
            sources: std::iter::once(("array-entry".to_owned(), independent_source.clone()))
                .collect(),
        };
        let retained = RetainedOriginClosure::with_expected(independent);
        let mut capture = CatalogCapture::default();
        retained.project(&mut capture);
        project_rows(
            &mut capture,
            paths,
            &tables,
            &[],
            ProvenanceMode::MarkersOnly,
            Some(&retained),
        );
        let bytes = format!(
            r#"{{"table":{},"independent":{},"provenance":{}}}"#,
            catalog["table"], catalog["independent"], catalog["provenance"],
        );
        let observed = capture.read(bytes.as_bytes())?;
        for (path, table) in paths.into_iter().zip(&tables) {
            check_table(&observed, path, table)?;
        }
        retained.counts(&observed)
    };
    assert_eq!(compare(&full)?, (2, 2));
    let mut changed = full.clone();
    changed["provenance"]["uses"][1]["role"] = json!("changed");
    assert!(compare(&changed).is_err_and(|error| error.to_string().contains("use differs")));
    full["provenance"]["uses"][0]["id"] = json!("unrelated");
    assert!(
        compare(&full).is_err_and(|error| error.to_string().contains("reference is unresolved"))
    );
    Ok(())
}

#[test]
fn mixed_marker_scope_checks_rows_texts_and_selected_source_uses() -> TestResult {
    let mut input = mixed_full_catalog();
    assert_eq!(
        verify_mixed_markers(&input)?,
        (3, 3),
        "two row families and one protected text retain their original contributors"
    );
    input["provenance"]["uses"][1]["id"] = json!("unused");
    assert!(
        verify_mixed_markers(&input).is_err(),
        "the bare array must verify its own source use"
    );
    let mut absent = mixed_full_catalog();
    absent
        .as_object_mut()
        .ok_or("catalog object")?
        .remove("array");
    assert!(
        verify_mixed_markers(&absent).is_err(),
        "a missing bare array must fail closed"
    );
    Ok(())
}

fn mixed_full_catalog() -> Value {
    let field = |value: i32, id: &str| {
        json!({
            "state": "present", "value": value, "containsEncryptedSource": true,
            "sourceSetComplete": true, "sourceUsesRefs": [id],
        })
    };
    json!({
        "table": {"availability": "available", "rows": [field(7, "table-use")]},
        "array": [field(8, "array-use")],
        "texts": {"gameTexts": [
            {"id":{"state":"present","value":"outside"},"payload":{"sourceUsesRefs":["absent-unrelated-use"]}},
            {"id":{"state":"present","value":"wanted"},"payload":field(9, "text-use")},
        ]},
        "provenance": {
            "uses": [
                {"id":"table-use","source":"table-entry"},
                {"id":"array-use","source":"array-entry"},
                {"id":"text-use","source":"locale"},
            ],
            "sources": [
                {"id":"table-entry","ancestors":[]},
                {"id":"array-entry","ancestors":[]},
                {"id":"locale","ancestors":[]},
            ],
        },
    })
}

fn verify_mixed_markers(full: &Value) -> TestResult<(usize, usize)> {
    let marker =
        |value: i32| json!({"state":"present","value":value,"containsEncryptedSource":true});
    let tables = [Table::from_wire(
        DatasetAvailability::Available,
        vec![marker(7)],
        RowSelection::All,
        ProvenanceMode::MarkersOnly,
    )?];
    let rows = [marker(8)];
    let mut texts = ScopedTextProof::default();
    texts.retain_markers(
        &[] as &[Value],
        &[json!({"id":{"state":"present","value":"wanted"},"payload":marker(9)})],
    )?;
    let originals = RetainedOriginClosure::default();
    let scope = SupplementalScope::RetainedMarker {
        origins: &originals,
        texts: Some(&texts),
    };
    let origins = Origins::default();
    let mut capture = CatalogCapture::default();
    scope.project(&mut capture, &origins);
    project_rows(
        &mut capture,
        ["/table"],
        &tables,
        &[("/array", &rows)],
        ProvenanceMode::MarkersOnly,
        scope.retained_marker(),
    );
    let mut bytes = Vec::new();
    let mut serializer = serde_json::Serializer::new(&mut bytes);
    let mut document = serializer.serialize_map(None)?;
    for member in ["table", "provenance", "texts", "array"] {
        if let Some(value) = full.get(member) {
            document.serialize_entry(member, value)?;
        }
    }
    document.end()?;
    let selected = capture.read(bytes.as_slice())?;
    check_table(&selected, "/table", &tables[0])?;
    check_row_array_count(&selected, "/array", rows.len())?;
    scope.verify(&selected)?;
    originals.finish(&selected, || {
        let mut inventory = CatalogCapture::default();
        originals.project(&mut inventory);
        Ok(inventory.read(bytes.as_slice())?)
    })
}

struct CaptureFixture {
    input: Value,
    turret: Vec<Value>,
    documents: Vec<Value>,
    names: BTreeSet<&'static str>,
    origins: Origins,
}

impl CaptureFixture {
    fn new() -> Self {
        let turret = vec![json!({"owner": 1}), json!({"owner": 2})];
        let documents = vec![
            json!({"kind": "general"}),
            json!({"kind": "virtualReality"}),
        ];
        let used = json!({"id": "u", "source": "s"});
        let source = json!({"id": "s", "path": "fixture"});
        Self {
            input: json!({
                "texts": {"publicNames": [{"id": {"value": "skip"}}, {"id": {"value": "keep"}}]},
                "configurations": {
                    "turretHealth": {"rows": turret},
                    "clientProfileSettings": {"documents": documents}
                },
                "provenance": {"uses": [used], "sources": [source]}
            }),
            turret,
            documents,
            names: BTreeSet::from(["keep"]),
            origins: Origins {
                uses: std::iter::once(("u".to_owned(), used)).collect(),
                sources: std::iter::once(("s".to_owned(), source)).collect(),
            },
        }
    }

    fn capture(&self) -> CatalogCapture<Projection<'_>> {
        let mut capture = CatalogCapture::default();
        capture.project(
            "/texts/publicNames",
            Projection::MiningRows(MiningRows::Texts(&self.names, None)),
        );
        capture.project(
            &format!("{TURRET}/rows"),
            Projection::Rows(ComparedRows::table(TURRET, &self.turret, RowSelection::All)),
        );
        capture.project(
            PROFILES,
            Projection::Rows(ComparedRows::bare_array(
                PROFILES,
                &self.documents,
                RowSelection::All,
            )),
        );
        capture.project(
            USES,
            Projection::Origins(SelectedOrigins(&self.origins.uses)),
        );
        capture.project(
            SOURCES,
            Projection::Origins(SelectedOrigins(&self.origins.sources)),
        );
        capture
    }
}

#[test]
fn shared_capture_preserves_selected_mining_rows_and_ordered_supplemental_rows() -> TestResult {
    let fixture = CaptureFixture::new();
    let capture = fixture.capture();
    let bytes = serde_json::to_vec(&fixture.input)?;
    let selected = capture.read(bytes.as_slice())?;
    assert_eq!(
        selected.pointer("/texts/publicNames"),
        Some(&json!([{"id": {"value": "keep"}}])),
        "Mining keeps the selected text identity"
    );
    assert_eq!(
        selected.pointer(&format!("{TURRET}/rows")),
        Some(&json!(2)),
        "all turret rows compared"
    );
    assert_eq!(
        selected.pointer(PROFILES),
        Some(&json!(2)),
        "both profile roles compared"
    );
    fixture.origins.verify(&selected)?;
    for path in [format!("{TURRET}/rows"), PROFILES.to_owned()] {
        let mut changed = fixture.input.clone();
        changed
            .pointer_mut(&path)
            .and_then(Value::as_array_mut)
            .ok_or("fixture rows")?
            .reverse();
        assert!(
            capture
                .read(serde_json::to_vec(&changed)?.as_slice())
                .is_err(),
            "row order must remain exact at {path}"
        );
    }
    Ok(())
}

#[test]
fn shared_capture_rejects_changed_origin_and_trailing_or_truncated_json() -> TestResult {
    let fixture = CaptureFixture::new();
    let capture = fixture.capture();
    let mut changed = fixture.input.clone();
    changed["provenance"]["sources"][0]["path"] = json!("wrong");
    let selected = capture.read(serde_json::to_vec(&changed)?.as_slice())?;
    assert!(
        fixture.origins.verify(&selected).is_err(),
        "contributing source values remain exact"
    );
    let mut bytes = serde_json::to_vec(&fixture.input)?;
    bytes.extend_from_slice(b"{}");
    assert!(
        capture.read(bytes.as_slice()).is_err(),
        "a second JSON document is rejected"
    );
    bytes.truncate(bytes.len() - 3);
    assert!(
        capture.read(bytes.as_slice()).is_err(),
        "a truncated document is rejected"
    );
    Ok(())
}
