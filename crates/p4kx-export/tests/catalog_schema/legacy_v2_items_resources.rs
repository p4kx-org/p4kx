// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check the component joins behind physical Item values and resource flows.

use serde_json::Value;

use super::{Result, Routes, source};
use crate::schema_navigation;

pub(super) fn check(routes: &mut Routes<'_>) -> Result {
    let durability = routes.configuration("durability")?;
    routes.typed(
        "/stats/health",
        durability,
        "health/value",
        "ResourceFloat32",
    )?;
    let clothing = routes.configuration("clothing")?;
    routes.take("/stats/clothing")?;
    for (name, target) in [
        ("gForceResistance", "flight/value/gForceResistance/value"),
        (
            "radiationCapacity",
            "radiationResistance/value/maximumRadiationCapacity/value",
        ),
        (
            "radiationDissipationRate",
            "radiationResistance/value/radiationDissipationRate/value",
        ),
        (
            "temperatureResistanceMax",
            "temperatureResistance/value/maxResistance/value",
        ),
        (
            "temperatureResistanceMin",
            "temperatureResistance/value/minResistance/value",
        ),
    ] {
        routes.typed(
            &format!("/stats/clothing/{name}"),
            clothing,
            target,
            "ResourceFloat32",
        )?;
    }
    quantum_drive(routes)?;
    flows(routes)
}

fn quantum_drive(routes: &mut Routes<'_>) -> Result {
    let drive = routes.configuration("quantumDrives")?;
    routes.take("/stats/quantumDrive")?;
    for name in ["disconnectRange", "fuelRequirement", "jumpRange"] {
        routes.typed(
            &format!("/stats/quantumDrive/{name}"),
            drive,
            &format!("{name}/value"),
            "ResourceNumber",
        )?;
    }
    let standard = schema_navigation::schema_from(routes.schema, drive, "standard/value")?;
    for name in [
        "cooldownTime",
        "driveSpeed",
        "engageSpeed",
        "spoolUpTime",
        "stageOneAccelRate",
        "stageTwoAccelRate",
    ] {
        routes.typed(
            &format!("/stats/quantumDrive/{name}"),
            standard,
            &format!("{name}/value"),
            "ResourceNumber",
        )?;
    }
    Ok(())
}

fn flows(routes: &mut Routes<'_>) -> Result {
    let schema = routes.schema;
    let component = routes.configuration("resourceComponents")?;
    let state = schema_navigation::schema_from(schema, component, "states/value/[]/value")?;
    routes.take("/stats/resourceStates")?;
    routes.scalar(
        "/stats/resourceStates/[]/name",
        state,
        "name/value",
        "string",
    )?;
    source::check_paths(schema, state, &["sourcePosition/value"])?;
    signatures(routes, state)?;
    let deltas = schema_navigation::schema_from(schema, state, "deltas/value/[]/value")?;
    for direction in ["generation", "consumption"] {
        for kind in [direction, "conversion", "storage"] {
            let delta = source::variant(deltas, "kind", kind)?;
            source::check_paths(schema, delta, &["sourceType/value", "sourcePosition/value"])?;
            super::check_type(
                schema,
                delta,
                &format!("{direction}/value"),
                "ResourceDeltaAmount",
            )?;
        }
    }
    let amount = schema
        .pointer("/$defs/ResourceDeltaAmount")
        .ok_or("resource delta side")?;
    source::check_paths(schema, amount, &["resource/value"])?;
    let unit = schema_navigation::schema_from(schema, amount, "resourceAmountPerSecond/value")?;
    check_units(schema, unit)?;
    let flows = "/stats/resourceStates/[]/flows";
    routes.take(flows)?;
    for field in ["amount", "direction", "kind", "resource", "unit"] {
        routes.take(&format!("{flows}/[]/{field}"))?;
    }
    for (family, field) in [("cooler", "coolingRate"), ("powerPlant", "powerOutput")] {
        let root = format!("/stats/{family}");
        routes.take(&root)?;
        routes.take(&format!("{root}/{field}"))?;
        routes.take(&format!("{root}/unit"))?;
    }
    Ok(())
}

fn check_units(schema: &Value, unit: &Value) -> Result {
    for (kind, field) in [
        ("centiResourceUnit", "centiResourceUnits"),
        ("microResourceUnit", "microResourceUnits"),
        ("standardResourceUnit", "standardResourceUnits"),
        ("powerSegmentResourceUnit", "units"),
    ] {
        let branch = source::variant(unit, "kind", kind)?;
        source::check_paths(schema, branch, &["sourceType/value", "additionalFields"])?;
        super::check_type(schema, branch, &format!("{field}/value"), "ResourceNumber")?;
    }
    for kind in ["base", "unknownUnit"] {
        let branch = source::variant(unit, "kind", kind)?;
        source::check_paths(schema, branch, &["sourceType/value", "additionalFields"])?;
    }
    Ok(())
}

fn signatures(routes: &mut Routes<'_>, state: &Value) -> Result {
    let schema = routes.schema;
    for (name, target) in [
        ("emSignature", "EMSignature"),
        ("irSignature", "IRSignature"),
    ] {
        let old = format!("/stats/resourceStates/[]/{name}");
        routes.take(&old)?;
        let values = schema_navigation::schema_from(
            schema,
            state,
            &format!("signatureParams/value/{target}/value"),
        )?;
        routes.typed(
            &format!("{old}/nominal"),
            values,
            "nominalSignature/value",
            "ResourceFloat32",
        )?;
        routes.floats(&old, values, &["decayRate"])?;
    }
    Ok(())
}
