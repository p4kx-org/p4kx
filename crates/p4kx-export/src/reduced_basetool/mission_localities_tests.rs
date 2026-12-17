// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{ArchiveBuilder, GlobalIniBuilder, TestEntry};
use serde_json::{Value, json};

use self::fixture::Case;
use super::super::selected_texts::SelectedTexts;
use super::super::starmap_objects::{self, Dependencies};
use super::{PATH, RecordTargets, ReducedError};
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractSnapshot,
    ParsedCatalogQueries,
};

#[path = "mission_localities_fixture.rs"]
mod fixture;

#[test]
fn selected_locality_preserves_physical_links_and_starmap_names() -> TestResult {
    inspect(Case::Ordered, |parsed, contracts, scratch| {
        let empty = RecordTargets::default();
        let dependencies = Dependencies {
            types: &empty,
            amenities: &empty,
        };
        let mut texts = SelectedTexts::default();
        let objects = starmap_objects::collect(parsed, &dependencies, scratch, None, &mut texts)?;
        let staged = super::collect(parsed, contracts, &objects.targets, scratch, None)?;
        let table = serde_json::to_value(staged)?;
        let [locality] = array(&table, "/rows")? else {
            return Err("only the referenced physical locality".into());
        };
        let [contract] = contracts.rows.as_slice() else {
            return Err("one selected contract".into());
        };
        assert_eq!(
            json!(contract.base.offered_at.locality_guids),
            json!([locality.pointer("/guid/value").ok_or("locality GUID")?]),
            "the nominal offer joins the emitted locality"
        );
        assert_eq!(
            locality.pointer("/recordName/value"),
            Some(&json!("MissionLocality.Selected")),
            "the original name identifies the referenced Record"
        );
        for field in ["guid", "recordName", "availableLocations"] {
            assert_eq!(
                locality.pointer(&format!("/{field}/containsEncryptedSource")),
                Some(&json!(true)),
                "the locality retains the encrypted source of {field}"
            );
        }
        check_locations(
            locality,
            &serde_json::to_value(objects.table)?,
            &serde_json::to_value(texts)?,
        )?;
        assert!(
            matches!(
                super::collect(parsed, contracts, &empty, scratch, None),
                Err(ReducedError::UnresolvedRecordLink { path: PATH, .. })
            ),
            "a present location requires its physical starmap object"
        );
        Ok(())
    })
}

fn check_locations(locality: &Value, objects: &Value, texts: &Value) -> TestResult {
    let [south, null, north, repeat, dangling] = array(locality, "/availableLocations/value")?
    else {
        return Err("five original slots".into());
    };
    assert_eq!(south, repeat, "the repeated link retains its position");
    assert_eq!(
        null.get("state"),
        Some(&json!("null")),
        "the empty slot survives"
    );
    assert_eq!(
        dangling.pointer("/value/status"),
        Some(&json!("dangling")),
        "an unresolved source reference keeps its diagnostic"
    );
    let targets = array(objects, "/rows")?;
    let labels = array(texts, "/gameTexts")?;
    for (slot, expected) in [(south, "South"), (north, "North")] {
        assert_eq!(
            slot.get("containsEncryptedSource"),
            Some(&json!(true)),
            "the slot retains its own source"
        );
        let guid = slot.pointer("/value/guid/value").ok_or("linked GUID")?;
        let index = slot
            .pointer("/value/targetRecordIndex/value")
            .ok_or("physical target")?;
        let object = targets
            .iter()
            .find(|row| {
                row.pointer("/guid/value") == Some(guid)
                    && row.pointer("/recordIndex/value") == Some(index)
            })
            .ok_or("matching starmap object")?;
        let name = object
            .pointer("/name/value")
            .ok_or("object text reference")?;
        let label = labels
            .iter()
            .find(|row| row.pointer("/id/value") == Some(name))
            .ok_or("staged starmap name")?;
        assert_eq!(
            label.pointer("/translations/value/en/displayText/value"),
            Some(&json!(expected)),
            "the authored order leads to the correct starmap names"
        );
    }
    Ok(())
}

#[test]
fn absent_location_field_keeps_its_source_state() -> TestResult {
    inspect(Case::AbsentField, |parsed, contracts, scratch| {
        let staged = super::collect(parsed, contracts, &RecordTargets::default(), scratch, None)?;
        let table = serde_json::to_value(staged)?;
        assert_eq!(
            table.pointer("/rows/0/availableLocations/state"),
            Some(&json!("absent")),
            "the source declares no list"
        );
        Ok(())
    })
}

#[test]
fn a_missing_contract_locality_fails_the_reduced_export() -> TestResult {
    inspect(Case::MissingLocality, |parsed, contracts, scratch| {
        assert!(
            matches!(
                super::collect(parsed, contracts, &RecordTargets::default(), scratch, None),
                Err(ReducedError::IncompleteScope(PATH))
            ),
            "the offer must have a matching locality in the same document"
        );
        Ok(())
    })
}

fn array<'a>(value: &'a Value, path: &str) -> TestResult<&'a [Value]> {
    value
        .pointer(path)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing array {path}").into())
}

fn inspect(
    case: Case,
    check: impl FnOnce(&ParsedCatalogQueries<'_>, &ContractSnapshot<'_>, &Path) -> TestResult,
) -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    let labels = GlobalIniBuilder::new()
        .text("north", "North")
        .text("south", "South")
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::database(case)).encrypted())
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            labels,
        ))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_contracts(CatalogRecordSelection::RecordIndex(0), None, |contracts| {
        check(&parsed, &contracts, scratch.path())
    })?
}
