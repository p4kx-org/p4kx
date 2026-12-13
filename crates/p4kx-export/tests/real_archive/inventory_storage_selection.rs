// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::Kind;
use p4kx_extraction::{DataForge, Record, StructValue, TreeBuilder, Value as Original};

use super::TestResult;

pub(super) const ATTACHABLE: &str = "SAttachableComponentParams";
pub(super) const STORAGE: &str = "SCItemInventoryContainerComponentParams";
pub(super) const VEHICLE: &str = "VehicleComponentParams";
pub(super) const METADATA: &str = "SEntityComponentObjectMetadataParams";
pub(super) const CONTAINER: &str = "InventoryContainer";

#[derive(Default)]
pub(super) struct Samples {
    pub(super) owners: BTreeSet<u32>,
    pub(super) definitions: BTreeSet<u32>,
    roles: BTreeSet<Role>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Wearable,
    Storage,
    Vehicle,
    Metadata,
}

impl Samples {
    fn complete(&self) -> bool {
        [Role::Wearable, Role::Storage, Role::Vehicle, Role::Metadata]
            .into_iter()
            .all(|role| self.roles.contains(&role))
    }

    fn retain(
        &mut self,
        forge: &DataForge<'_>,
        record: &Record<'_>,
        component: &StructValue<'_>,
        kind: Kind,
    ) -> TestResult {
        let selected = match component.type_name() {
            ATTACHABLE if !self.roles.contains(&Role::Wearable) => {
                matches!(component.field("AttachDef"), Some(Original::Struct(attachment))
                    if matches!(attachment.field("Type"), Some(Original::String(kind) | Original::Enum(kind))
                        if kind.starts_with("Char_Clothing_")))
                    .then_some(Role::Wearable)
            }
            STORAGE if !self.roles.contains(&Role::Storage) => {
                if let Some(Original::Reference(target)) = component.field("containerParams") {
                    let definition = forge.record(target.record_index()).ok_or("resolved storage target")?;
                    if definition.guid() == target.guid() && definition.type_name()? == CONTAINER {
                        self.definitions.insert(definition.index());
                        Some(Role::Storage)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            VEHICLE if kind == Kind::Ships && !self.roles.contains(&Role::Vehicle) => {
                (matches!(component.field("maxBoundingBoxSize"), Some(Original::Struct(_)))
                    && component.field("inventoryContainerParams").is_some())
                    .then_some(Role::Vehicle)
            }
            METADATA if !self.roles.contains(&Role::Metadata) => {
                matches!(component.field("hasLocalBounds"), Some(Original::Bool(_)))
                    .then_some(Role::Metadata)
            }
            _ => None,
        };
        if let Some(role) = selected {
            self.roles.insert(role);
            self.owners.insert(record.index());
        }
        Ok(())
    }
}

pub(super) fn nominate(forge: &DataForge<'_>) -> TestResult<Samples> {
    let mut probes = Vec::new();
    for source_type in [ATTACHABLE, STORAGE, VEHICLE, METADATA] {
        let probe = forge
            .pointer_probe("Components", source_type)
            .ok_or("required inventory component declaration")?;
        let strict = forge
            .strict_pointer_probe("Components", source_type)
            .ok_or("verified inventory component declaration")?;
        probes.push((probe, strict));
    }
    let mut samples = Samples::default();
    let mut trees = TreeBuilder::new();
    for record in forge.records() {
        let item = admitted(&record, Kind::Items)?;
        let ship = admitted(&record, Kind::Ships)?;
        if !item && !ship {
            continue;
        }
        let mut contains = false;
        for (probe, strict) in &probes {
            let found = trees.holds(probe, &record)?;
            if trees.holds(strict, &record)? != found {
                return Err("original inventory component probes disagree".into());
            }
            contains |= found;
        }
        if !contains {
            continue;
        }
        let tree = trees.build(&record)?;
        let Some(Original::Array(components)) = tree.field("Components") else {
            return Err("probed original inventory Components array".into());
        };
        for slot in components {
            if let Original::Struct(component) = slot {
                let kind = if ship { Kind::Ships } else { Kind::Items };
                samples.retain(forge, &record, component, kind)?;
            }
        }
        if samples.complete() {
            return Ok(samples);
        }
    }
    Err("the Build lacks a positive wearable, storage, Ship or metadata source witness".into())
}

fn admitted(record: &Record<'_>, kind: Kind) -> TestResult<bool> {
    let rule = kind.rule().ok_or("canonical inventory owner rule")?;
    if record.type_name()? != rule.type_name {
        return Ok(false);
    }
    let path = record.record_path()?;
    Ok(rule.matches_path(path) && !p4kx_export::is_kind_leftover(kind, path, record.name()?))
}

pub(super) fn has_occupancy(component: &StructValue<'_>) -> bool {
    let Some(Original::Struct(attachment)) = component.field("AttachDef") else {
        return false;
    };
    [
        "inventoryOccupancyVolume",
        "inventoryOccupancyDimensions",
        "inventoryOccupancyLocalBoundsMin",
        "inventoryOccupancyLocalBoundsMax",
        "inventoryOccupancyDimensionsUIOverride",
        "inventoryOccupancyFixedGridDimensionsUIV4",
    ]
    .into_iter()
    .any(|name| attachment.field(name).is_some())
}
