// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestValue};
use serde_json::{Value, json};

use super::{NamedJurisdictions, PATH, SOURCE_TYPE};
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::law::LawFamily;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::guid_text::CatalogGuid;
use crate::reduced_basetool::ReducedError;
use crate::reduced_basetool::selected_texts::SelectedTexts;
use crate::reduced_basetool::starmap_objects::{self, Dependencies};
use crate::reduced_basetool::starmap_objects_tests::fixture::{self, KNOWN_ICON, NavIcon};
use crate::reduced_basetool::starmap_objects_tests::{with_database, with_inputs};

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
    with_inputs(NavIcon::Declared, |parsed, scratch, dependencies, texts| {
        let (objects, laws) = stage(parsed, scratch, dependencies, texts)?;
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
    })
}

#[test]
fn every_name_keeps_the_canonical_state_value_and_marker() -> TestResult {
    with_inputs(NavIcon::Declared, |parsed, scratch, _, texts| {
        let canonical = canonical(parsed)?;
        let identities: Vec<_> = canonical.iter().map(|row| row.identity).collect();
        let table = collect(parsed, scratch, &identities, texts)?;
        let names: Vec<_> = rows(&table)?.iter().map(|row| &row["name"]).collect();
        assert_eq!(names.len(), 3, "a named, an unnamed and an unused one");
        assert_eq!(
            names,
            canonical.iter().map(|row| &row.name).collect::<Vec<_>>()
        );
        Ok(())
    })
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
fn a_dangling_link_gets_no_row() -> TestResult {
    let data = fixture::database(NavIcon::Declared).record(outpost());
    let link = link_without_row(&data)?;
    assert_eq!(link["status"], "dangling");
    assert_eq!(link["guid"]["state"], "present");
    Ok(())
}

#[test]
fn a_named_jurisdiction_must_exist_at_its_physical_record() -> TestResult {
    with_inputs(NavIcon::Declared, |parsed, scratch, _, texts| {
        let [law, other, _] = identities(parsed)?;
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
    })
}

#[test]
fn one_record_cannot_have_two_guids() -> TestResult {
    with_inputs(NavIcon::Declared, |parsed, _, _, _| {
        let [law, other, _] = identities(parsed)?;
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
    let unlinked = stage_error(&unreadable())?;
    assert!(matches!(
        unlinked.downcast_ref(),
        Some(ReducedError::IncompleteScope(PATH))
    ));
    Ok(())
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
        with_database(&data, |parsed, scratch, _, texts| {
            assert_eq!(
                collect(parsed, scratch, &[], texts)?,
                json!({"availability": availability, "rows": []})
            );
            Ok(())
        })?;
    }
    Ok(())
}

fn outpost() -> TestRecord {
    fixture::object(OUTPOST_ID, OUTPOST)
        .value("navIcon", TestValue::text(KNOWN_ICON))
        .value("jurisdiction", TestValue::Reference(TARGET_ID))
}

/// Returns the link of the added object after checking that only the shared fixture has a row.
fn link_without_row(data: &DataForgeBuilder) -> TestResult<Value> {
    let mut link = Value::Null;
    with_database(data, |parsed, scratch, dependencies, texts| {
        let (objects, laws) = stage(parsed, scratch, dependencies, texts)?;
        let [law] = laws.as_slice() else {
            return Err("the jurisdiction of the shared fixture alone".into());
        };
        assert_eq!(law["className"]["value"], "FixtureLaw");
        let object = objects
            .iter()
            .find(|object| object["className"]["value"] == OUTPOST)
            .ok_or("the object with the added link")?;
        link = object["jurisdiction"]["value"].clone();
        Ok(())
    })?;
    Ok(link)
}

fn stage_error(data: &DataForgeBuilder) -> TestResult<Box<dyn Error>> {
    let mut error = None;
    with_database(data, |parsed, scratch, dependencies, texts| {
        error = stage(parsed, scratch, dependencies, texts).err();
        Ok(())
    })?;
    error.ok_or_else(|| "the stage must fail".into())
}

fn stage(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    dependencies: &Dependencies<'_>,
    texts: &mut SelectedTexts,
) -> TestResult<(Vec<Value>, Vec<Value>)> {
    let objects = starmap_objects::collect(parsed, dependencies, scratch, None, texts)?;
    let laws = super::collect(parsed, objects.jurisdictions, scratch, None, texts)?;
    let objects = serde_json::to_value(objects.table)?;
    let laws = serde_json::to_value(laws)?;
    Ok((rows(&objects)?.to_vec(), rows(&laws)?.to_vec()))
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

fn identities(parsed: &ParsedCatalogQueries<'_>) -> TestResult<[Identity; 3]> {
    let identities: Vec<_> = canonical(parsed)?.iter().map(|row| row.identity).collect();
    identities
        .try_into()
        .map_err(|_| "the three fixture jurisdictions".into())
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
                .collect()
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
