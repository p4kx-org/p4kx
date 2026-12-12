// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{StructValue, Value as Original};
use serde_json::Value;

use super::TestResult;
use super::values;
use super::values::Check;

pub(super) fn vector(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    let fields = match source.type_name() {
        "Vec2" => &["x", "y"][..],
        "Vec3" => &["x", "y", "z"][..],
        _ => return Err("original inventory vector type".into()),
    };
    for &name in fields {
        check.scalar(source.field(name), values::field(row, name)?)?;
    }
    check.unit(source, row, fields)
}

pub(super) fn capacity(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    let (kind, amount) = match source.type_name() {
        "SStandardCargoUnit" => ("standardCargoUnit", Some("standardCargoUnits")),
        "SCentiCargoUnit" => ("centiCargoUnit", Some("centiSCU")),
        "SMicroCargoUnit" => ("microCargoUnit", Some("microSCU")),
        "SBaseCargoUnit" => ("base", None),
        _ => ("unknownUnit", None),
    };
    values::require(
        values::field(row, "kind")? == kind,
        "original inventory capacity unit differs",
    )?;
    if let Some(name) = amount {
        check.scalar(source.field(name), values::field(row, name)?)?;
        check.unit(source, row, &[name])
    } else {
        check.unit(source, row, &[])
    }
}

pub(super) fn definition(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    filters(
        check,
        source.field("excludedItemSubTypes"),
        values::field(row, "excludedItemSubTypes")?,
    )?;
    check.owned(
        source.field("interiorDimensions"),
        values::field(row, "interiorDimensions")?,
        vector,
    )?;
    check.owned(
        source.field("inventoryType"),
        values::field(row, "inventoryType")?,
        policy,
    )?;
    check.unit(
        source,
        row,
        &[
            "excludedItemSubTypes",
            "interiorDimensions",
            "inventoryType",
        ],
    )
}

fn policy(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    let kind = match source.type_name() {
        "InventoryOpenContainerType" => {
            open(check, source, row)?;
            "open"
        }
        "InventoryClosedContainerType" => {
            check.owned(
                source.field("capacity"),
                values::field(row, "capacity")?,
                capacity,
            )?;
            check.unit(source, row, &["capacity"])?;
            "closed"
        }
        "InventoryContainerTypeBase" => {
            check.unit(source, row, &[])?;
            "base"
        }
        _ => {
            check.unit(source, row, &[])?;
            "unknownType"
        }
    };
    values::require(
        values::field(row, "kind")? == kind,
        "original inventory policy class differs",
    )
}

fn open(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    check.owned(
        source.field("gridCellSize"),
        values::field(row, "gridCellSize")?,
        grid,
    )?;
    for name in [
        "minPermittedItemSize",
        "maxPermittedItemSize",
        "gridPosOffset",
    ] {
        check.owned(source.field(name), values::field(row, name)?, vector)?;
    }
    for name in [
        "isExternalContainer",
        "maxPercentageErasedOnParentDestruction",
        "randomDestructionDistributionExponent",
        "appliedForceOnParentDestruction",
    ] {
        check.scalar(source.field(name), values::field(row, name)?)?;
    }
    filters(
        check,
        source.field("overrideStorableItemTypes"),
        values::field(row, "overrideStorableItemTypes")?,
    )?;
    check.unit(
        source,
        row,
        &[
            "gridCellSize",
            "minPermittedItemSize",
            "maxPermittedItemSize",
            "gridPosOffset",
            "isExternalContainer",
            "maxPercentageErasedOnParentDestruction",
            "randomDestructionDistributionExponent",
            "appliedForceOnParentDestruction",
            "overrideStorableItemTypes",
        ],
    )
}

fn grid(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    let (kind, amount) = match source.type_name() {
        "InventoryContainerGridCellSizeCentimeters" => ("centimeters", Some("centimeters")),
        "InventoryContainerGridCellSizeMeters" => ("meters", Some("meters")),
        "InventoryContainerGridCellSizeBase" => ("base", None),
        _ => ("unknownUnit", None),
    };
    values::require(
        values::field(row, "kind")? == kind,
        "original inventory grid unit differs",
    )?;
    if let Some(name) = amount {
        check.scalar(source.field(name), values::field(row, name)?)?;
        check.unit(source, row, &[name])
    } else {
        check.unit(source, row, &[])
    }
}

fn filters(check: Check, source: Option<&Original<'_>>, row: &Value) -> TestResult {
    check.array(source, row, |check, original, row| {
        check.owned(Some(original), row, filter)
    })
}

fn filter(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    check.scalar(source.field("itemType"), values::field(row, "itemType")?)?;
    check.array(
        source.field("itemSubTypes"),
        values::field(row, "itemSubTypes")?,
        |check, original, row| check.scalar(Some(original), row),
    )?;
    check.unit(source, row, &["itemType", "itemSubTypes"])
}
