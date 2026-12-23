// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use serde_json::{Value, json};

use super::fixture::NavIcon;
use super::{TestResult, with_inputs};
use crate::catalog_queries::law::LawFamily;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::guid_text::CatalogGuid;
use crate::reduced_basetool::jurisdictions::{self, NamedJurisdictions, PATH};
use crate::reduced_basetool::selected_texts::SelectedTexts;
use crate::reduced_basetool::{ReducedError, starmap_objects};

struct Canonical {
    index: u32,
    guid: CatalogGuid,
    name: Value,
}

#[test]
fn a_jurisdiction_named_twice_appears_once_with_identity_name_and_text() -> TestResult {
    with_inputs(NavIcon::Declared, |parsed, scratch, dependencies, texts| {
        let objects = starmap_objects::collect(parsed, dependencies, scratch, None, texts)?;
        let table = jurisdictions::collect(parsed, &objects.jurisdictions, scratch, None, texts)?;
        let table = serde_json::to_value(table)?;
        let [law] = array(&table, "/rows")? else {
            return Err("the named jurisdiction alone".into());
        };
        let objects = serde_json::to_value(objects.table)?;
        for object in array(&objects, "/rows")? {
            let link = &object["jurisdiction"]["value"];
            assert_eq!(link["guid"], law["guid"]);
            assert_eq!(link["targetRecordIndex"], law["recordIndex"]);
        }
        assert_eq!(law["className"]["value"], "FixtureLaw");
        assert_eq!(law["name"]["state"], "present");
        assert_eq!(law["name"]["containsEncryptedSource"], true);
        let fields: Vec<_> = law.as_object().ok_or("row")?.keys().collect();
        assert_eq!(
            fields,
            ["className", "guid", "name", "recordIndex", "recordPath"],
            "identity and name without law settings"
        );
        check_texts(law, &serde_json::to_value(texts)?)
    })
}

#[test]
fn every_name_keeps_the_canonical_state_value_and_marker() -> TestResult {
    with_inputs(NavIcon::Declared, |parsed, scratch, _, texts| {
        let canonical = canonical(parsed)?;
        let table = collect(parsed, scratch, &canonical, texts)?;
        let names: Vec<_> = array(&table, "/rows")?
            .iter()
            .map(|row| &row["name"])
            .collect();
        assert_eq!(names.len(), 3, "a named, an unnamed and an unused one");
        assert_eq!(
            names,
            canonical.iter().map(|row| &row.name).collect::<Vec<_>>()
        );
        Ok(())
    })
}

#[test]
fn a_named_jurisdiction_must_exist_at_its_physical_record() -> TestResult {
    with_inputs(NavIcon::Declared, |parsed, scratch, _, texts| {
        let mut rows = canonical(parsed)?;
        let law = rows.first_mut().ok_or("jurisdiction")?;
        for index in [0, u32::MAX] {
            law.index = index;
            let result = collect(parsed, scratch, std::slice::from_ref(law), texts);
            let error = result.err().ok_or("a missing target must fail")?;
            assert!(
                matches!(
                    error.downcast_ref(),
                    Some(ReducedError::IncompleteScope(PATH))
                ),
                "no jurisdiction at Record {index}"
            );
        }
        Ok(())
    })
}

fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    rows: &[Canonical],
    texts: &mut SelectedTexts,
) -> TestResult<Value> {
    let mut named = NamedJurisdictions::default();
    for row in rows {
        named.insert(row.index, row.guid)?;
    }
    let table = jurisdictions::collect(parsed, &named, scratch, None, texts)?;
    Ok(serde_json::to_value(table)?)
}

fn check_texts(law: &Value, texts: &Value) -> TestResult {
    let [text] = array(texts, "/publicNames")? else {
        return Err("a jurisdiction no object names adds no text".into());
    };
    assert_eq!(text["id"]["value"], law["name"]["value"]);
    for (language, expected) in [("en", "Law"), ("de", "Gesetz")] {
        assert_eq!(
            text.pointer(&format!("/translations/value/{language}/displayText/value")),
            Some(&json!(expected)),
            "{language} name"
        );
    }
    Ok(())
}

fn canonical(parsed: &ParsedCatalogQueries<'_>) -> TestResult<Vec<Canonical>> {
    parsed.with_law(
        LawFamily::Jurisdictions,
        CatalogRecordSelection::All,
        None,
        |snapshot| {
            let family = snapshot.jurisdictions.ok_or("canonical jurisdictions")?;
            family
                .rows
                .iter()
                .map(|row| {
                    Ok(Canonical {
                        index: *row.source.record_index().value().ok_or("index")?,
                        guid: *row.source.guid.value().ok_or("GUID")?,
                        name: json!({
                            "state": row.name.state(),
                            "value": row.name.value(),
                            "containsEncryptedSource": row.name.origin().contains_encrypted_source(),
                        }),
                    })
                })
                .collect()
        },
    )?
}

fn array<'a>(value: &'a Value, path: &str) -> TestResult<&'a [Value]> {
    value
        .pointer(path)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing array {path}").into())
}
