// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{RecordTree, StructValue, Value as Original};
use serde::Serialize;
use serde_json::{Value, json};

use super::TestResult;
use super::selection::{self, ATTACHABLE, METADATA, STORAGE, VEHICLE};
use super::units;
use super::values;
pub(super) use super::values::Check;

enum BoundsKind {
    Occupancy,
    Vehicle,
    Metadata,
}

impl BoundsKind {
    const fn wire_name(&self) -> &'static str {
        match self {
            Self::Occupancy => "itemOccupancy",
            Self::Vehicle => "vehicleBounds",
            Self::Metadata => "objectMetadata",
        }
    }
}

pub(super) fn bounds(
    tree: &RecordTree<'_>,
    rows: &[impl Serialize],
    check: Check,
) -> TestResult<usize> {
    let mut output = rows.iter();
    let mut count = 0;
    for (ordinal, slot) in components(tree)?.iter().enumerate() {
        let Original::Struct(component) = slot else {
            continue;
        };
        let kind = match component.type_name() {
            ATTACHABLE if selection::has_occupancy(component) => BoundsKind::Occupancy,
            VEHICLE if component.field("maxBoundingBoxSize").is_some() => BoundsKind::Vehicle,
            METADATA => BoundsKind::Metadata,
            _ => continue,
        };
        let row = serde_json::to_value(output.next().ok_or("missing original bounds slot")?)?;
        identity(tree, component, ordinal, &row, check)?;
        values::require(
            values::field(&row, "kind")? == kind.wire_name(),
            "original inventory bounds family differs",
        )?;
        match kind {
            BoundsKind::Occupancy => check.owned(
                component.field("AttachDef"),
                values::field(&row, "attachDef")?,
                occupancy,
            )?,
            BoundsKind::Vehicle => check.owned(
                component.field("maxBoundingBoxSize"),
                values::field(&row, "maxBoundingBoxSize")?,
                units::vector,
            )?,
            BoundsKind::Metadata => check.scalar(
                component.field("hasLocalBounds"),
                values::field(&row, "hasLocalBounds")?,
            )?,
        }
        count += 1;
    }
    values::require(
        output.next().is_none(),
        "SDK added an unselected bounds slot",
    )?;
    Ok(count)
}

pub(super) fn storage(
    tree: &RecordTree<'_>,
    rows: &[impl Serialize],
    check: Check,
) -> TestResult<usize> {
    let mut output = rows.iter();
    let mut count = 0;
    for (ordinal, slot) in components(tree)?.iter().enumerate() {
        let Original::Struct(component) = slot else {
            continue;
        };
        let vehicle = match component.type_name() {
            STORAGE => false,
            VEHICLE if component.field("inventoryContainerParams").is_some() => true,
            _ => continue,
        };
        let row = serde_json::to_value(output.next().ok_or("missing original storage slot")?)?;
        identity(tree, component, ordinal, &row, check)?;
        if vehicle {
            values::require(
                values::field(&row, "kind")? == "vehicleStorage",
                "original Vehicle storage family",
            )?;
            check.reference(
                component.field("inventoryContainerParams"),
                values::field(&row, "inventoryContainerParams")?,
            )?;
        } else {
            values::require(
                values::field(&row, "kind")? == "itemStorage",
                "original Item storage family",
            )?;
            check.reference(
                component.field("containerParams"),
                values::field(&row, "containerParams")?,
            )?;
            for name in ["openInventoryInteraction", "openLootingInteraction"] {
                check.weak(component.field(name), values::field(&row, name)?)?;
            }
            check.scalar(
                component.field("canAutoStoreRestrictedItems"),
                values::field(&row, "canAutoStoreRestrictedItems")?,
            )?;
            check.unit(
                component,
                &row,
                &[
                    "containerParams",
                    "openInventoryInteraction",
                    "openLootingInteraction",
                    "canAutoStoreRestrictedItems",
                ],
            )?;
        }
        count += 1;
    }
    values::require(
        output.next().is_none(),
        "SDK added an unselected storage slot",
    )?;
    Ok(count)
}

pub(super) fn definition(
    tree: &RecordTree<'_>,
    rows: &[impl Serialize],
    check: Check,
) -> TestResult {
    let [row] = rows else {
        return Err("the direct linked definition needs exactly one physical row".into());
    };
    values::require(
        tree.type_name() == selection::CONTAINER,
        "the original linked target is not an InventoryContainer",
    )?;
    let row = serde_json::to_value(row)?;
    check.leaf(
        values::field(&row, "guid")?,
        &json!(tree.guid().to_string()),
    )?;
    check.leaf(
        values::field(&row, "recordIndex")?,
        &json!(tree.record_index()),
    )?;
    check.leaf(
        values::field(&row, "recordPath")?,
        &json!(tree.record_path()),
    )?;
    units::definition(check, tree.root(), &row)
}

fn occupancy(check: Check, source: &StructValue<'_>, row: &Value) -> TestResult {
    check.owned(
        source.field("inventoryOccupancyVolume"),
        values::field(row, "inventoryOccupancyVolume")?,
        units::capacity,
    )?;
    for name in [
        "inventoryOccupancyDimensions",
        "inventoryOccupancyLocalBoundsMin",
        "inventoryOccupancyLocalBoundsMax",
        "inventoryOccupancyDimensionsUIOverride",
        "inventoryOccupancyFixedGridDimensionsUIV4",
    ] {
        check.owned(source.field(name), values::field(row, name)?, units::vector)?;
    }
    Ok(())
}

fn identity(
    tree: &RecordTree<'_>,
    component: &StructValue<'_>,
    ordinal: usize,
    row: &Value,
    check: Check,
) -> TestResult {
    check.leaf(
        values::field(row, "ownerGuid")?,
        &json!(tree.guid().to_string()),
    )?;
    check.leaf(
        values::field(row, "ownerRecordIndex")?,
        &json!(tree.record_index()),
    )?;
    check.leaf(
        values::field(row, "componentOrdinal")?,
        &json!(u32::try_from(ordinal)?),
    )?;
    check.leaf(
        values::field(row, "sourceType")?,
        &json!(component.type_name()),
    )
}

fn components<'tree, 'source>(
    tree: &'tree RecordTree<'source>,
) -> TestResult<&'tree [Original<'source>]> {
    let Some(Original::Array(values)) = tree.field("Components") else {
        return Err("original selected inventory Components".into());
    };
    Ok(values)
}
