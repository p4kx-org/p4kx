// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, ContractKey};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestInstance, TestValue};
use serde_json::Value;

use super::super::{full_catalog, markers};
use super::{TestResult, fixture, origins};
use crate::health_origin_assertions as proof;
use crate::mission_values_fixture::{self as values, Owner};
use crate::scoped_fixture::property;

#[path = "catalog_contract_dependency_origins.rs"]
mod dependencies;

fn properties() -> Vec<TestValue> {
    let option = TestInstance::new("MissionPropertyValueOption_StringHash")
        .value("value", TestValue::text("Small"))
        .value("weighting", TestValue::Single(0.25))
        .value(
            "dependentProperties",
            TestValue::Array(vec![TestValue::Struct(
                TestInstance::new("DependentMissionProperty")
                    .value("values", TestValue::Array(vec![TestValue::Null])),
            )]),
        );
    vec![property(
        "Size",
        TestInstance::new("MissionPropertyValue_StringHash")
            .value("options", TestValue::Array(vec![TestValue::Struct(option)])),
    )]
}

#[test]
fn string_aliases_keep_original_proof_and_summary_paths() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let database =
        values::database(properties(), Owner::Generator).record(fixture::selected(properties()));
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let outside = entry
        .open()?
        .records()
        .find(|record| matches!(record.type_name(), Ok("ContractGenerator")))
        .ok_or("first alias")?
        .index();
    let full = full_catalog(&archive)?;
    let mut options = crate::commodity_v3_fixture::options();
    options.publication_mode = p4kx_export::CatalogPublicationMode::DiagnosticPartial;
    let built = p4kx_export::build_catalog(&archive, &options)?;
    let marker: Value = serde_json::from_slice(built.json())?;
    assert_eq!(
        marker["catalog"]["missionPropertySets"],
        markers(&full["missionPropertySets"])?,
        "both catalog modes select identical aliases and preserve each marker"
    );
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    let key = ContractKey::new(
        crate::commodity_v3_fixture::guid(fixture::SELECTED_CONTRACT).parse()?,
        None,
    );
    parsed.with_contract_summary(key, None, |summary| -> TestResult {
        assert!(
            !summary.location_sets.is_empty(),
            "identical aliases survive marker comparison"
        );
        for set in &summary.location_sets {
            let compact = serde_json::to_value(set)?;
            let original = proof::rows(&full, "/missionPropertySets")?
                .iter()
                .find(|row| row["guid"] == compact["guid"])
                .ok_or("identical aliases survive Full comparison")?;
            verify_slot(&full, outside, original, &compact)?;
        }
        Ok(())
    })??;
    Ok(())
}

fn verify_slot(full: &Value, outside: u32, original: &Value, compact: &Value) -> TestResult {
    let property = proof::at(original, "/properties/0")?;
    let slot = proof::at(compact, "/properties/0")?;
    for (source, target) in [
        ("/variable", "/variable"),
        ("/token", "/token"),
        ("/valueType", "/valueType"),
        ("/value/options", "/stringOptions"),
    ] {
        let origin = field_origin(property, source)?;
        check(full, outside, origin)?;
        assert_eq!(
            field_origin(slot, target)?,
            &markers(origin)?,
            "summary marker at {target}"
        );
    }
    let option = proof::at(property, "/value/options/0")?;
    assert_eq!(
        proof::at(slot, "/stringOptions/0")?,
        &markers(option)?,
        "summary options retain all markers"
    );
    assert_eq!(
        option["value"], "Small",
        "the authored scalar stays unchanged"
    );
    for path in [
        "/value",
        "/textId",
        "/weighting",
        "/debugForceChooseThisOption",
        "/dependentProperties",
        "/dependentProperties/0/property",
        "/dependentProperties/0/values",
        "/dependentProperties/0/values/0",
    ] {
        check(full, outside, field_origin(option, path)?)?;
    }
    assert_ne!(
        proof::at(field_origin(option, "/value")?, "/sourceUsesRefs")?,
        proof::at(field_origin(option, "/weighting")?, "/sourceUsesRefs")?,
        "the value and weighting refer to distinct original fields"
    );
    Ok(())
}

fn field_origin<'a>(owner: &'a Value, path: &str) -> TestResult<&'a Value> {
    proof::at(owner, "/fieldOrigins")?
        .get(path)
        .ok_or_else(|| format!("missing marker for {path}").into())
}

fn check(full: &Value, outside: u32, origin: &Value) -> TestResult {
    assert_eq!(
        origin["containsEncryptedSource"], true,
        "the source entry is encrypted"
    );
    assert_eq!(
        origin["sourceSetComplete"], true,
        "the authored field has complete proof"
    );
    let uses = proof::uses(full, origin)?;
    assert!(!uses.is_empty(), "Full exposes exact physical source uses");
    for used in uses {
        assert!(
            origins::cites_owner(used, outside),
            "the first physical alias supplied the value"
        );
        proof::source(full, used)?;
    }
    Ok(())
}
