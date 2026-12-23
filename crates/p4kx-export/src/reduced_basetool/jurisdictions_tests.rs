// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestValue};
use serde_json::{Value, json};

use super::{NamedJurisdictions, PATH, SOURCE_TYPE};
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::law::LawFamily;
use crate::catalog_queries::starmap::{
    StarmapDefinitionFamily, StarmapDefinitionRows, StarmapDefinitionSelection,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::definition_reference::DefinitionStatus;
use crate::guid_text::CatalogGuid;
use crate::reduced_basetool::ReducedError;
use crate::reduced_basetool::selected_texts::SelectedTexts;
use crate::reduced_basetool::starmap_objects::{self, Dependencies};
use crate::reduced_basetool::starmap_objects_fixture::{self as fixture, KNOWN_ICON, NavIcon};

const DERIVED: &str = "FixtureLocalJurisdiction";
const OUTPOST: &str = "FixtureOutpost";
const OUTPOST_ID: u128 = 0x1177_9160;
const TARGET_ID: u128 = 0x1177_9161;
/// The Record index behind those of the shared fixture.
const FIRST_ADDED: u32 = 8;

#[derive(Clone, Copy)]
struct Identity {
    index: u32,
    guid: CatalogGuid,
}

struct Canonical {
    identity: Identity,
    name: Value,
}

#[test]
fn a_jurisdiction_named_twice_appears_once_with_identity_name_and_text() -> TestResult {
    fixture::with_database(
        &fixture::database(NavIcon::Declared),
        |parsed, scratch, dependencies, texts| {
            let Staged { objects, laws } = stage(parsed, scratch, dependencies, texts)?;
            let [law] = laws.as_slice() else {
                return Err("the named jurisdiction alone".into());
            };
            for object in &objects {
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
        },
    )
}

#[test]
fn every_name_keeps_the_canonical_state_value_and_marker() -> TestResult {
    fixture::with_database(
        &fixture::database(NavIcon::Declared),
        |parsed, scratch, _, texts| {
            let canonical = canonical(parsed)?;
            let identities = canonical.each_ref().map(|row| row.identity);
            let table = collect(parsed, scratch, &identities, texts)?;
            let laws = rows(&table)?;
            assert_eq!(
                laws.len(),
                canonical.len(),
                "a named, an unnamed and an unused one"
            );
            let pairs = laws.iter().zip(&canonical);
            for (law, expected) in pairs {
                assert_eq!(law["name"], expected.name);
            }
            Ok(())
        },
    )
}

#[test]
fn a_link_to_a_derived_type_gets_no_row() -> TestResult {
    let data = fixture::database(NavIcon::Declared)
        .structure(TestStruct::new(DERIVED).parent(SOURCE_TYPE))
        .record(TestRecord::new(
            TARGET_ID,
            DERIVED,
            format!("{DERIVED}.FixtureLocalLaw"),
            "fixtures/FixtureLocalLaw.xml",
        ))
        .record(outpost());
    let link = link_without_row(&data)?;
    assert_eq!(link["status"], "present");
    assert_eq!(link["targetType"]["value"], DERIVED);
    assert_eq!(link["targetRecordIndex"]["value"], FIRST_ADDED);
    assert_eq!(link["recordPath"]["state"], "present");
    Ok(())
}

#[test]
fn a_jurisdiction_with_a_template_name_is_an_exact_target() -> TestResult {
    let data = fixture::database(NavIcon::Declared)
        .record(fixture::jurisdiction(TARGET_ID, "Fixture_Template", ""))
        .record(outpost());
    fixture::with_database(&data, |parsed, scratch, dependencies, texts| {
        let Staged { laws, .. } = stage(parsed, scratch, dependencies, texts)?;
        assert_eq!(laws.len(), 2);
        assert!(
            laws.iter()
                .any(|law| law["className"]["value"] == "Fixture_Template")
        );
        Ok(())
    })
}

#[test]
fn an_incompatible_target_is_skipped_even_with_the_exact_type_name() -> TestResult {
    let data = fixture::database(NavIcon::Declared);
    fixture::with_database(&data, |parsed, _, _, _| {
        let objects = StarmapDefinitionSelection::new(
            StarmapDefinitionFamily::Objects,
            CatalogRecordSelection::All,
        );
        parsed.with_starmap_definitions(objects, None, |snapshot| {
            let StarmapDefinitionRows::Objects(rows) = snapshot.rows else {
                return Err("canonical objects".into());
            };
            let object = rows.into_iter().next().ok_or("fixture object")?;
            let mut link = object
                .links
                .jurisdiction
                .into_value()
                .ok_or("fixture link")?;
            assert_eq!(link.target_type().value(), Some(&SOURCE_TYPE));
            link.status = DefinitionStatus::UnexpectedTargetType;
            let mut named = NamedJurisdictions::default();
            named.add(&link)?;
            named.finish()?;
            Ok(())
        })?
    })
}

#[test]
fn a_dangling_link_gets_no_row() -> TestResult {
    let data = fixture::database(NavIcon::Declared).record(outpost());
    let link = link_without_row(&data)?;
    assert_eq!(link["status"], "dangling");
    assert_eq!(link["guid"]["state"], "present");
    Ok(())
}

#[test]
fn a_named_jurisdiction_must_exist_at_its_physical_record() -> TestResult {
    fixture::with_database(
        &fixture::database(NavIcon::Declared),
        |parsed, scratch, _, texts| {
            let [law, other, _] = canonical(parsed)?.map(|row| row.identity);
            for unresolved in [
                Identity { index: 0, ..law },
                Identity {
                    index: u32::MAX,
                    ..law
                },
                Identity {
                    guid: other.guid,
                    ..law
                },
            ] {
                let error = collect(parsed, scratch, &[other, unresolved], texts)
                    .err()
                    .ok_or("an unresolved target must fail")?;
                assert_unresolved(error.downcast_ref(), unresolved.index);
            }
            Ok(())
        },
    )
}

#[test]
fn one_record_cannot_have_two_guids() -> TestResult {
    fixture::with_database(&fixture::database(NavIcon::Declared), |parsed, _, _, _| {
        let [law, other, _] = canonical(parsed)?.map(|row| row.identity);
        let mut named = NamedJurisdictions::default();
        named.insert(law.index, law.guid)?;
        named.insert(law.index, law.guid)?;
        let conflict = named.insert(law.index, other.guid);
        assert_unresolved(conflict.as_ref().err(), law.index);
        Ok(())
    })
}

#[test]
fn an_unreadable_jurisdiction_is_named_when_an_object_links_to_it() -> TestResult {
    let unreadable = || {
        fixture::database(NavIcon::Declared).record(
            fixture::jurisdiction(TARGET_ID, "FixtureBrokenLaw", "").with_instance_index(u16::MAX),
        )
    };
    let linked = stage_error(&unreadable().record(outpost()))?;
    assert_unresolved(linked.downcast_ref(), FIRST_ADDED);
    fixture::with_database(&unreadable(), |parsed, scratch, dependencies, texts| {
        let Staged { laws, .. } = stage(parsed, scratch, dependencies, texts)?;
        assert_eq!(laws.len(), 1);
        assert_eq!(laws[0]["className"]["value"], "FixtureLaw");
        Ok(())
    })
}

#[test]
fn availability_follows_the_declared_type() -> TestResult {
    let undeclared = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("FixtureUnrelated"));
    for (data, availability) in [
        (fixture::database(NavIcon::Declared), "available"),
        (undeclared, "absent"),
    ] {
        fixture::with_database(&data, |parsed, scratch, _, texts| {
            assert_eq!(
                collect(parsed, scratch, &[], texts)?,
                json!({"availability": availability, "rows": []})
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[must_use]
fn outpost() -> TestRecord {
    fixture::object(OUTPOST_ID, OUTPOST)
        .value("navIcon", TestValue::text(KNOWN_ICON))
        .value("jurisdiction", TestValue::Reference(TARGET_ID))
}

/// Returns the link of the added object after checking that only the shared fixture has a row.
fn link_without_row(data: &DataForgeBuilder) -> TestResult<Value> {
    fixture::with_database(data, |parsed, scratch, dependencies, texts| {
        let Staged { objects, laws } = stage(parsed, scratch, dependencies, texts)?;
        let [law] = laws.as_slice() else {
            return Err("the jurisdiction of the shared fixture alone".into());
        };
        assert_eq!(law["className"]["value"], "FixtureLaw");
        let mut object = objects
            .into_iter()
            .find(|object| object["className"]["value"] == OUTPOST)
            .ok_or("the object with the added link")?;
        Ok(object["jurisdiction"]["value"].take())
    })
}

fn stage_error(data: &DataForgeBuilder) -> TestResult<Box<dyn Error>> {
    fixture::with_database(data, |parsed, scratch, dependencies, texts| {
        stage(parsed, scratch, dependencies, texts)
            .err()
            .ok_or_else(|| "the stage must fail".into())
    })
}

struct Staged {
    objects: Vec<Value>,
    laws: Vec<Value>,
}

fn stage(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    dependencies: &Dependencies<'_>,
    texts: &mut SelectedTexts,
) -> TestResult<Staged> {
    let objects = starmap_objects::collect(parsed, dependencies, scratch, None, texts)?;
    let laws = super::collect(parsed, objects.jurisdictions, scratch, None, texts)?;
    Ok(Staged {
        objects: into_rows(serde_json::to_value(objects.table)?)?,
        laws: into_rows(serde_json::to_value(laws)?)?,
    })
}

fn into_rows(mut table: Value) -> TestResult<Vec<Value>> {
    match table["rows"].take() {
        Value::Array(rows) => Ok(rows),
        _ => Err("expected staged rows".into()),
    }
}

fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    identities: &[Identity],
    texts: &mut SelectedTexts,
) -> TestResult<Value> {
    let mut named = NamedJurisdictions::default();
    for identity in identities {
        named.insert(identity.index, identity.guid)?;
    }
    let table = super::collect(parsed, named, scratch, None, texts)?;
    Ok(serde_json::to_value(table)?)
}

fn assert_unresolved(error: Option<&ReducedError>, record: u32) {
    assert!(
        matches!(
            error,
            Some(ReducedError::UnresolvedRecordLink { path: PATH, index }) if *index == record
        ),
        "expected Record {record}, found {error:?}"
    );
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

fn canonical(parsed: &ParsedCatalogQueries<'_>) -> TestResult<[Canonical; 3]> {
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
                        identity: Identity {
                            index: *row.source.record_index().value().ok_or("index")?,
                            guid: *row.source.guid.value().ok_or("GUID")?,
                        },
                        name: json!({
                            "state": row.name.state(),
                            "value": row.name.value(),
                            "containsEncryptedSource": row.name.origin().contains_encrypted_source(),
                        }),
                    })
                })
                .collect::<TestResult<Vec<_>>>()?
                .try_into()
                .map_err(|_| "the three fixture jurisdictions".into())
        },
    )?
}

fn rows(table: &Value) -> TestResult<&[Value]> {
    array(table, "/rows")
}

fn array<'a>(value: &'a Value, path: &str) -> TestResult<&'a [Value]> {
    value
        .pointer(path)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing array {path}").into())
}
