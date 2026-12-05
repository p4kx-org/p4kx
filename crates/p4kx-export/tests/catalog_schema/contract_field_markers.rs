// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::Value;

use super::{TestResult, minimal_catalog};

#[test]
fn contract_projection_requires_immediate_source_markers() -> TestResult {
    let validator = jsonschema::validator_for(&p4kx_export::catalog_schema())?;
    let catalog = minimal_catalog();
    assert!(validator.is_valid(&catalog), "the minimal catalog is valid");
    for path in [
        "/fieldOrigins/~1handlerIndex",
        "/fieldOrigins/~1templatePreShowObjectives",
        "/fieldOrigins/~1hasCalculatedRewardOnSuccess",
        "/fieldOrigins/~1standingRequirements~10~1includePrerequisiteWhenSharing",
        "/cooldownLayer",
        "/cooldownLayers/abandonedCooldownTimeVariation",
        "/hasPersonalCooldown",
        "/personalCooldownTime",
        "/timeToComplete",
        "/buyInAmount",
        "/canBeShared/value",
        "/canBeShared/layer",
        "/maxPlayersPerInstance/value",
        "/hideInMobiGlas/layer",
        "/completionSelectionComplete",
        "/completionRequirements",
        "/completionRequirements/value/0/level",
        "/completionRequirements/value/0/prerequisiteIndex",
        "/completionRequirements/value/0/requiredCompletedContractTags/value/0",
        "/completionRequirements/value/0/excludedCompletedContractTags",
        "/completionRequirements/value/0/requiredCountValue",
        "/completionRequirements/value/0/excludedCountValue",
        "/completionRequirements/value/0/includePrerequisiteWhenSharing",
        "/requiredIntros",
        "/requiredIntros/value/0/tagGuid",
        "/requiredIntros/value/0/introContracts",
        "/requiredIntros/value/0/introContracts/value/0",
    ] {
        let mut missing = catalog.clone();
        let row = &mut missing["projections"]["contracts"]["rows"][0];
        let cell = row
            .pointer_mut(path)
            .and_then(Value::as_object_mut)
            .ok_or(path)?;
        assert!(cell.remove("containsEncryptedSource").is_some(), "{path}");
        assert!(
            !validator.is_valid(&missing),
            "origin is required at {path}"
        );
    }
    let mut missing = catalog;
    missing["projections"]["contracts"]["rows"][0]["fieldOrigins"]
        .as_object_mut()
        .ok_or("contract origins")?
        .remove("/handlerIndex");
    assert!(
        !validator.is_valid(&missing),
        "a required pointer cannot be omitted"
    );
    Ok(())
}
