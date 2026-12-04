// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use serde_json::{Value, json};

use super::super::ReducedError;
use super::super::contracts;
use super::super::selected_texts::SelectedTexts;
use super::{ContractPosition, PATH, collect};
use crate::catalog_queries::CatalogRecordSelection;

#[path = "mission_title_fixture.rs"]
mod fixture;

use self::fixture::{
    archive, archive_with_dangling_title, archive_with_missing_template_defaults, session,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[test]
fn mission_titles_retain_ordered_physical_links_and_protected_bilingual_closure() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = archive(scratch.path())?;
    let session = session(&archive)?;
    session.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |mut input| -> TestResult {
            let mut texts = SelectedTexts::default();
            let table = collect(&input, scratch.path(), None, &mut texts)?;
            let table = serde_json::to_value(table)?;
            let texts = serde_json::to_value(texts)?;
            let rows = array(&table, "rows")?;
            assert_eq!(rows.len(), 3, "two parent contracts and one sub contract");
            for (row, original) in rows.iter().zip(&input.rows) {
                assert_eq!(
                    row.get("contract"),
                    Some(&serde_json::to_value(ContractPosition::from(
                        &original.base.source
                    ))?),
                    "the title uses the same physical position as its canonical contract"
                );
                check_text(
                    row,
                    "title",
                    &texts,
                    "Parent title",
                    Some("Auftrag"),
                    "fixture_title",
                )?;
                check_text(
                    row,
                    "description",
                    &texts,
                    "Parent description",
                    None,
                    "fixture_description",
                )?;
            }
            assert_distinct_contract_positions(rows);
            let no_names: &[Value] = &[];
            assert_eq!(array(&texts, "publicNames")?, no_names);
            assert_eq!(array(&texts, "gameTexts")?.len(), 2);

            input.mission_titles.swap(0, 1);
            assert!(matches!(
                collect(&input, scratch.path(), None, &mut SelectedTexts::default()),
                Err(ReducedError::IncompleteScope(PATH))
            ));
            Ok(())
        },
    )??;
    Ok(())
}

fn assert_distinct_contract_positions(rows: &[Value]) {
    assert!(
        rows.iter().any(|row| row
            .pointer("/contract/subContractIndex")
            .is_some_and(Value::is_string)),
        "the sub contract includes its own physical position"
    );
    assert!(
        rows.iter()
            .any(|row| row.pointer("/contract/recordIndex") == Some(&Value::from(1)))
            && rows
                .iter()
                .any(|row| row.pointer("/contract/recordIndex") == Some(&Value::from(0))),
        "the two original Generator owners remain distinguishable"
    );
}

#[test]
fn reduced_contracts_share_title_coordinates_and_keep_layered_choices() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = archive(scratch.path())?;
    session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |input| verify_contracts(&input, scratch.path()),
    )??;
    Ok(())
}

#[test]
fn reduced_contracts_keep_only_markers_at_their_projected_paths() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = archive(scratch.path())?;
    session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |mut input| -> TestResult {
            let stage = |rows: &crate::catalog_queries::ContractSnapshot<'_>| {
                contracts::stage(rows, scratch.path(), None, &mut SelectedTexts::default())
            };
            let table = serde_json::to_value(stage(&input)?.rows)?;
            let mut saw_requirement = false;
            for (row, original) in array(&table, "rows")?.iter().zip(&input.rows) {
                let mut expected = json!({});
                for (path, origin) in original.base.field_origins.iter() {
                    let path = path.as_str();
                    if row.pointer(path).is_some() {
                        expected[path] =
                            json!({"containsEncryptedSource": origin.contains_encrypted_source()});
                    }
                }
                let markers = &row["fieldOrigins"];
                assert_eq!(markers, &expected);
                assert!(markers.get("/handlerNotForRelease").is_some());
                assert!(markers.get("/standingRequirements").is_some());
                assert!(markers.get("/source/handlerIndex").is_none());
                if !original.base.standing_requirements.is_empty() {
                    saw_requirement = true;
                    assert!(markers.get("/standingRequirements/0/exclude").is_some());
                    assert!(
                        markers
                            .get("/standingRequirements/0/minStandingGuid")
                            .is_some()
                    );
                }
            }
            assert!(saw_requirement);
            let first = input.rows.first_mut().ok_or("missing contract")?;
            first.base.field_origins = p4kx_extraction::FieldOrigins::new();
            assert!(matches!(
                stage(&input),
                Err(ReducedError::IncompleteScope(contracts::PATH))
            ));
            Ok(())
        },
    )??;
    Ok(())
}

fn check_release_flags(contract: &Value) {
    assert_eq!(
        contract.get("handlerNotForRelease"),
        Some(&json!(true)),
        "a restricted handler keeps its rows"
    );
    assert_eq!(
        contract.get("handlerWorkInProgress"),
        Some(&json!(false)),
        "explicit false survives reduction"
    );
    assert_eq!(
        contract.get("notForRelease"),
        Some(&Value::Null),
        "the parent has no release declaration"
    );
}

fn verify_contracts(
    input: &crate::catalog_queries::ContractSnapshot<'_>,
    scratch: &Path,
) -> TestResult {
    let mut texts = SelectedTexts::default();
    let staged = contracts::stage(input, scratch, None, &mut texts)?;
    let contract_table = serde_json::to_value(staged.rows)?;
    let title_table = serde_json::to_value(staged.titles)?;
    let contracts = array(&contract_table, "rows")?;
    let titles = array(&title_table, "rows")?;
    assert_eq!(
        contracts.len(),
        3,
        "all three canonical contract occurrences"
    );
    assert_eq!(
        contracts.len(),
        titles.len(),
        "each contract has one title occurrence"
    );
    for (contract, title) in contracts.iter().zip(titles) {
        check_release_flags(contract);
        assert_eq!(
            contract.get("source"),
            title.get("contract"),
            "the two projections share exact physical ownership"
        );
        assert_eq!(
            contract.pointer("/title/value"),
            title.pointer("/title/key/value"),
            "the contract refers to the same protected title key"
        );
        assert_eq!(
            contract.pointer("/canBeShared/value/value"),
            Some(&json!(true)),
            "sub contracts preserve the parent's chosen sharing value"
        );
        assert_eq!(
            contract.pointer("/canBeShared/layer/value"),
            Some(&json!("contract")),
            "the selected layer remains explicit"
        );
        assert_eq!(
            contract.pointer("/canBeShared/value/containsEncryptedSource"),
            Some(&json!(true)),
            "the original selected value retains its marker"
        );
    }
    let wire = serde_json::to_string(&contract_table)?;
    assert!(
        !wire.contains("sourceUsesRefs"),
        "detailed use lists stay out of this wire shape"
    );
    assert!(
        !wire.contains("sourceSetComplete"),
        "the immediate marker carries the selected classification"
    );
    Ok(())
}

#[test]
fn keeps_a_title_with_one_verified_missing_template() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = archive_with_dangling_title(scratch.path(), false)?;
    session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |input| -> TestResult {
            let mut texts = SelectedTexts::default();
            let staged = contracts::stage(&input, scratch.path(), None, &mut texts)?;
            let contracts = serde_json::to_value(staged.rows)?;
            let titles = serde_json::to_value(staged.titles)?;
            let rows = array(&contracts, "rows")?;
            let title_rows = array(&titles, "rows")?;
            assert_eq!(rows.len(), 3);
            assert_eq!(title_rows.len(), 3);
            let diagnostic = json!({
                "kind": "verifiedMissingTemplateTarget",
                "targetGuid": {
                    "state": "present",
                    "value": "11111111-1111-1111-1111-111111111111",
                    "containsEncryptedSource": true
                }
            });
            for ((contract, title), canonical) in
                rows.iter().zip(title_rows).zip(&input.mission_titles)
            {
                assert_eq!(contract["source"], title["contract"]);
                if canonical.contract.record_index() != 1 {
                    assert!(contract.get("titleDiagnostic").is_none());
                    assert!(title.get("titleDiagnostic").is_none());
                    continue;
                }
                let original = serde_json::to_value(canonical)?;
                assert!(original.get("missing_template_target").is_none());
                assert_eq!(contract["titleDiagnostic"], diagnostic);
                assert_eq!(title["titleDiagnostic"], diagnostic);
                assert_eq!(contract["title"]["state"], "unreadable");
                assert_eq!(contract["title"]["value"], Value::Null);
                assert_eq!(contract["title"], title["title"]["key"]);
                assert_eq!(title["title"]["key"], original["title"]["key"]);
                assert_eq!(title["title"]["translations"], json!({}));
                assert_eq!(contract["templateGuid"], Value::Null);
                assert_eq!(contract["illegal"]["value"]["value"], false);
                assert!(contract.pointer("/illegal/diagnostic").is_none());
                assert!(contract.pointer("/canBeShared/diagnostic").is_none());
            }
            let selected = serde_json::to_value(texts)?;
            assert_eq!(array(&selected, "gameTexts")?.len(), 2);
            Ok(())
        },
    )??;
    Ok(())
}

#[test]
fn rejects_a_dangling_template_with_another_failed_title_selector() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = archive_with_dangling_title(scratch.path(), true)?;
    session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |input| {
            assert!(matches!(
                contracts::stage(&input, scratch.path(), None, &mut SelectedTexts::default()),
                Err(ReducedError::IncompleteScope(PATH))
            ));
        },
    )?;
    Ok(())
}

#[test]
fn missing_template_retains_both_dependent_contract_choices() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = archive_with_missing_template_defaults(scratch.path())?;
    session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |input| -> TestResult {
            let mut texts = SelectedTexts::default();
            let staged = contracts::stage(&input, scratch.path(), None, &mut texts)?;
            let contract_table = serde_json::to_value(staged.rows)?;
            let title_table = serde_json::to_value(staged.titles)?;
            let contract_rows = array(&contract_table, "rows")?;
            let title_rows = array(&title_table, "rows")?;
            assert_eq!(contract_rows.len(), 3);
            assert_eq!(title_rows.len(), 3);
            for ((row, title), canonical) in contract_rows.iter().zip(title_rows).zip(&input.rows) {
                assert_eq!(row["source"], title["contract"]);
                if canonical.base.source.record_index() != 1 {
                    assert!(row.pointer("/illegal/diagnostic").is_none());
                    assert!(row.pointer("/canBeShared/diagnostic").is_none());
                    continue;
                }
                let key = row.get("titleDiagnostic").ok_or("title diagnosis")?;
                assert_eq!(title.get("titleDiagnostic"), Some(key));
                let facts = &canonical.base.facts.layered;
                for (field, original) in [
                    ("illegal", &facts.illegal),
                    ("canBeShared", &facts.can_be_shared),
                ] {
                    let choice = row.get(field).ok_or("reduced contract choice")?;
                    let wire = serde_json::to_value(original)?;
                    assert_eq!(choice.get("diagnostic"), Some(key));
                    for member in ["value", "layer"] {
                        let retained = choice.get(member).ok_or("reduced choice cell")?;
                        assert_eq!(retained.get("state"), Some(&json!("unreadable")));
                        assert_eq!(retained.get("value"), Some(&Value::Null));
                        assert_eq!(Some(retained), wire.get(member), "{field}/{member}");
                    }
                }
            }
            Ok(())
        },
    )??;
    Ok(())
}

fn array<'a>(data: &'a Value, name: &str) -> TestResult<&'a [Value]> {
    data.get(name)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected array {name}").into())
}

fn check_text(
    row: &Value,
    field: &str,
    texts: &Value,
    english: &str,
    german: Option<&str>,
    original_key: &str,
) -> TestResult {
    let field = row.get(field).ok_or("selected projected text")?;
    let reference = field
        .pointer("/key/value")
        .ok_or("protected text reference")?;
    let definition = array(texts, "gameTexts")?
        .iter()
        .find(|definition| definition.pointer("/id/value") == Some(reference))
        .ok_or("selected key in the protected text table")?;
    let key = definition.pointer("/key/value").and_then(Value::as_str);
    assert_eq!(
        key.and_then(|key| key.strip_prefix('@')),
        Some(original_key)
    );
    assert_eq!(
        field
            .pointer("/key/containsEncryptedSource")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert!(field.get("itemTokens").is_none());
    for (language, expected) in [("en", Some(english)), ("de", german)] {
        let translated = field
            .pointer(&format!("/translations/{language}"))
            .ok_or("canonical per-contract translation")?;
        let source = definition
            .pointer(&format!("/translations/value/{language}/displayText"))
            .ok_or("protected translation closure")?;
        for result in [translated, source] {
            assert_eq!(result.get("value").and_then(Value::as_str), expected);
            assert_eq!(
                result.get("state").and_then(Value::as_str),
                Some(if expected.is_some() {
                    "present"
                } else {
                    "absent"
                })
            );
            assert!(result.get("sourceUses").is_none());
        }
    }
    Ok(())
}
