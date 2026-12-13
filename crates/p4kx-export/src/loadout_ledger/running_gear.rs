// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{RunningGear, VehicleAggregateEvidence, VehicleImplementation};
use p4kx_extraction::{
    FieldOrigin, FieldOrigins, FieldPath, SharedFieldOrigin, SourceUseRole, SourceUses,
    SourceValue, SourcedValue,
};

use super::State;
use super::vehicle_capture;
use super::vehicle_stage::{Contributions, PendingVehicle};
use crate::catalog_read::original::{EntryCapture, VehicleCaller};
use crate::{CatalogError, ExportAccountingError};

struct SharedSelection<'a> {
    role: SourceUseRole,
    selectors: &'a VehicleAggregateEvidence,
    origin: SharedFieldOrigin,
}

pub(super) struct CapturedGear {
    aggregate: FieldOrigin,
    fields: Vec<(FieldPath, FieldOrigin)>,
}

pub(super) struct BoundGear {
    pub(super) value: SourcedValue<Box<RunningGear>>,
    pub(super) fields: FieldOrigins,
}

pub(super) fn capture(
    state: &State,
    pending: &PendingVehicle,
    caller: &VehicleCaller,
    entries: &EntryCapture<'_>,
    implementation: &VehicleImplementation,
) -> Result<Option<CapturedGear>, CatalogError> {
    let Some(aggregate) = implementation.running_gear_evidence() else {
        return Ok(None);
    };
    let collect = |groups: &[(SourceUseRole, &VehicleAggregateEvidence)]| {
        let mut proof = Contributions::default();
        for &(role, group) in groups {
            for site in group.selectors() {
                proof.add(vehicle_capture::bind_site(
                    state, pending, caller, entries, site, role,
                )?);
            }
            if !group.has_complete_coordinates() {
                proof.incomplete();
            }
        }
        Ok::<_, CatalogError>(proof)
    };
    let uses = entries.source_uses();
    let mut aggregate = collect(&aggregate)?.origin(uses);
    let mut previous: Option<SharedSelection<'_>> = None;
    let mut fields = Vec::new();
    for (pointer, groups) in implementation.running_gear_field_evidence() {
        let path = FieldPath::parse(pointer).map_err(CatalogError::field_path)?;
        let origin = if path.as_str() == "/modification" {
            let emitted = implementation
                .running_gear()
                .and_then(|gear| gear.modification.as_deref());
            let origin = vehicle_capture::modification_origin(
                caller,
                &pending.operands.modification,
                emitted,
                entries,
            )?;
            aggregate = uses.origin_with_origins([&aggregate, &origin], true)?;
            origin
        } else {
            // Adjacent fields often share the same immutable part selection.
            let [(role, selectors), labels, values] = groups;
            let selected = match &previous {
                Some(last) if last.role == role && std::ptr::eq(last.selectors, selectors) => last,
                _ => previous.insert(SharedSelection {
                    role,
                    selectors,
                    origin: collect(&[(role, selectors)])?.shared(uses),
                }),
            };
            let (inputs, complete) = collect(&[labels, values])?.into_parts();
            uses.origin_with_shared(&selected.origin, &inputs, complete)?
        };
        fields.push((path, origin));
    }
    Ok(Some(CapturedGear { aggregate, fields }))
}

pub(super) fn bind(
    pending: &mut PendingVehicle,
    uses: &SourceUses,
    selected_inputs: &FieldOrigin,
    measured: Option<Box<RunningGear>>,
) -> Result<BoundGear, CatalogError> {
    let value = match measured {
        Some(gear) => SourceValue::Present(gear),
        None if pending.unavailable_inputs() => SourceValue::Unreadable,
        None => SourceValue::Absent,
    };
    let selected = pending.selected.as_mut();
    let gear = selected.and_then(|vehicle| vehicle.gear_fields.take());
    if gear.is_some() != matches!(value, SourceValue::Present(_)) {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let mut parents = vec![selected_inputs];
    if let Some(vehicle) = &pending.selected {
        parents.push(&vehicle.rolling);
    }
    let mut fields = FieldOrigins::new();
    if let Some(gear) = &gear {
        parents.push(&gear.aggregate);
    }
    let value = uses.value_with_origins(value, &parents)?;
    if let Some(gear) = gear {
        for (path, local) in gear.fields {
            let origin = if path.as_str() == "/modification" {
                local
            } else {
                uses.origin_with_origins([selected_inputs, &local], true)?
            };
            fields
                .insert(path, origin)
                .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        }
    }
    Ok(BoundGear { value, fields })
}
