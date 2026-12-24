// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceUses, SourceValue};
use serde_json::{Value, json};

use super::source_values::{present, source};

pub(super) fn rows() -> Value {
    let absent = || source(SourceValue::Absent);
    json!([{
        "guid": present(json!("90000000-0000-4000-8000-000000000001")),
        "recordIndex": present(json!(2)),
        "recordName": present(json!("EntityClassDefinition.ACAS_Ship")),
        "className": present(json!("ACAS_Ship")),
        "recordPath": present(json!("libs/foundry/records/entities/spaceships/acas_ship")),
        "fileName": present(json!("libs/foundry/records/entities/spaceships/acas_ship.xml")),
        "sourceType": present(json!("EntityClassDefinition")),
        "metadataTag": absent(),
        "name": absent(),
        "description": absent(),
        "role": present(json!("name:27:@vehicle_class_lightfreight")),
        "career": absent(),
        "radarProperties": absent(),
        "crewSize": present(json!({"type": "int32", "value": 2})),
        "vehicleManufacturer": {"componentOrdinal": absent(), "manufacturer": absent()},
        "attachmentManufacturer": {
            "componentOrdinal": absent(), "attachDefPresent": absent(), "manufacturer": absent()
        },
        "vehicleDefinition": absent(),
        "vehicleKind": present(json!("spaceship")),
        "size": present(json!({"type": "int32", "value": 3})),
        "mass": present(json!(1210.0)),
        "massBasis": present(json!("parts")),
        "hullHealth": present(json!(600.0)),
        "runningGearOrigins": gear_origins(),
        "runningGear": running_gear(),
        "playability": present(json!("ai")),
        "variantOf": {
            "state": "present",
            "value": {
                "guid": present(json!("a0000000-0000-4000-8000-000000000001")),
                "targetRecordIndex": present(json!(0))
            },
            "containsEncryptedSource": true,
            "sourceSetComplete": true,
            "sourceUsesRefs": ["test:reference"],
            "sourceUseSetRef": 0,
            "failedSourceUseRefs": []
        },
        "insurance": present(json!({
            "staticElementOrdinal": present(json!(0)),
            "restoreOnClaim": present(json!(true)),
            "shipInsuranceParams": present(json!({
                "shipEntityClassName": present(json!("AEGS_Avenger_Titan")),
                "baseWaitTimeMinutes": single(8.5),
                "mandatoryWaitTimeMinutes": single(2.5),
                "expediteFee": present(json!({"type": "uint32", "value": 3200})),
                "additionalFields": {"roots": [], "values": []}
            })),
            "additionalFields": {"roots": [], "values": []}
        })),
        "playabilityInputs": {
            "crewManifestComponentOrdinal": absent(), "crewManifest": absent()
        }
    }])
}

fn running_gear() -> Value {
    present(json!({
        "wheels": [{"partPath": [0, 1], "settings": [{"axle": 0, "damping": -1.0}]}],
        "movement": [{"model": "Wheeled", "path": [1, 0], "settings": [
            {"kind": "gears", "path": [0], "ratios": [{"name": "first", "ratio": 2.0}]}]}]
    }))
}

pub(super) fn base_facts() -> Value {
    json!({"availability": "available", "rows": [{
        "shipGuid": present(json!("90000000-0000-4000-8000-000000000001")),
        "shipRecordIndex": present(json!(2)),
        "cargo": {
            "scu": present(json!(18.5)),
            "byUse": {
                "complete": true,
                "freightScu": present(json!(16.5)),
                "craftingScu": present(json!(2.0)),
                "miningScu": present(json!(0.0))
            },
            "scuComplete": true,
            "gridsWithIssue": present(json!(0)),
            "unresolvedLoadout": false,
            "mounts": []
        }
    }]})
}

fn single(value: f32) -> Value {
    present(json!({
        "type": "f32", "rawBits": format!("{:08x}", value.to_bits()), "finite": f64::from(value)
    }))
}

fn gear_origins() -> Value {
    let paths = [
        "/wheels",
        "/wheels/0/partPath",
        "/wheels/0/partPath/0",
        "/wheels/0/partPath/1",
        "/wheels/0/settings",
        "/wheels/0/settings/0/axle",
        "/wheels/0/settings/0/damping",
        "/movement",
        "/movement/0/model",
        "/movement/0/path",
        "/movement/0/path/0",
        "/movement/0/path/1",
        "/movement/0/settings",
        "/movement/0/settings/0/kind",
        "/movement/0/settings/0/path",
        "/movement/0/settings/0/path/0",
        "/movement/0/settings/0/ratios",
        "/movement/0/settings/0/ratios/0/name",
        "/movement/0/settings/0/ratios/0/ratio",
    ];
    let origin = json!(SourceUses::new().origin(&[], false));
    Value::Object(
        paths
            .into_iter()
            .map(|path| (path.to_owned(), origin.clone()))
            .collect(),
    )
}
