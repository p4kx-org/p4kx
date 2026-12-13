// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The standing range and the reputation prerequisites of contracts in the P4KX catalog.

use crate::catalog_contracts::{A, B, SUB_ONE, TestResult, build, entry};

use serde_json::{Value, json};

#[test]
fn missing_board_uses_the_nested_declaration_survey() -> TestResult {
    let (_, catalog) = build(None)?;
    let contract = entry(&catalog, A, None)?;
    assert_eq!(contract.get("missionBoardAvailability"), Some(&Value::Null));
    let markers = contract.get("fieldOrigins").ok_or("contract origins")?;
    let uses = |path: &str| -> TestResult<Vec<&Value>> {
        crate::health_origin_assertions::uses(&catalog, markers.get(path).ok_or("origin")?)
    };
    let board = uses("/missionBoardAvailability")?;
    let scope = uses("/localGeneratorScope")?;
    let survey = |sources: &[&Value]| -> TestResult<Value> {
        Ok(sources
            .iter()
            .find(|entry| {
                entry.pointer("/location/field").and_then(Value::as_str) == Some("$fields")
            })
            .and_then(|entry| entry.pointer("/location/indices"))
            .ok_or("physical declaration survey")?
            .clone())
    };
    assert_ne!(
        survey(&board)?,
        survey(&scope)?,
        "availability and handler have distinct owners"
    );
    assert!(
        board
            .iter()
            .all(|entry| entry.get("role").and_then(Value::as_str) == Some("selector"))
    );
    Ok(())
}

fn check_standing_origins(catalog: &Value, sub_one: &Value) -> TestResult {
    let markers = sub_one.get("fieldOrigins").ok_or("standing markers")?;
    let inherited = markers
        .get("/standingRequirements/1/includePrerequisiteWhenSharing")
        .ok_or("parent sharing rule")?;
    let own = markers
        .get("/standingRequirements/2/includePrerequisiteWhenSharing")
        .ok_or("child sharing rule")?;
    assert_ne!(
        inherited.get("sourceUsesRefs").ok_or("parent proof")?,
        own.get("sourceUsesRefs").ok_or("child proof")?,
        "sharing conditions keep their own physical slots"
    );
    for path in [
        "/standingRequirements",
        "/standingRequirements/0/level",
        "/standingRequirements/1/minStandingGuid",
        "/standingRequirements/2/maxStandingGuid",
    ] {
        assert!(
            sub_one.pointer(path).is_some(),
            "emitted standing value at {path}"
        );
        let marker = markers.get(path).ok_or(path)?;
        assert!(
            !crate::health_origin_assertions::uses(catalog, marker)?.is_empty(),
            "original inputs for {path}"
        );
    }
    Ok(())
}

#[test]
fn a_contract_lists_its_standing_range_and_the_requirements_of_every_level() -> TestResult {
    let (_, catalog) = build(None)?;
    let (low, high) = (
        "70000000-0000-4000-8000-000000000002",
        "70000000-0000-4000-8000-000000000001",
    );
    let requirement = |level: &str, exclude: bool, share: bool, standings: Option<(&str, &str)>| {
        json!({
            "level": level,
            "exclude": exclude,
            "includePrerequisiteWhenSharing": share,
            "factionReputationGuid": "60000000-0000-4000-8000-000000000001",
            "scopeGuid": "60000000-0000-4000-8000-000000000002",
            "minStandingGuid": standings.map(|(minimum, _)| minimum),
            "maxStandingGuid": standings.map(|(_, maximum)| maximum),
        })
    };
    let inherited = [
        requirement("handler", false, false, None),
        requirement("contract", false, true, Some((low, high))),
    ];
    let contract = entry(&catalog, A, None)?;
    assert_eq!(contract["minStandingGuid"], low);
    assert_eq!(contract["maxStandingGuid"], high);
    assert_eq!(contract["standingRequirements"], json!(inherited));
    let sub_one = entry(&catalog, A, Some(SUB_ONE))?;
    assert_eq!(
        sub_one["minStandingGuid"], low,
        "a sub contract shares them"
    );
    assert_eq!(
        sub_one["standingRequirements"],
        json!([
            inherited[0],
            inherited[1],
            requirement("subContract", true, false, Some((high, low)))
        ]),
        "the sub contract's own requirement comes last"
    );
    check_standing_origins(&catalog, sub_one)?;
    let bare = entry(&catalog, B, None)?;
    assert_eq!(bare["minStandingGuid"], Value::Null);
    assert_eq!(bare["maxStandingGuid"], Value::Null);
    assert_eq!(
        bare["standingRequirements"],
        json!([requirement("handler", false, false, None)]),
        "only the handler's"
    );
    Ok(())
}
