// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "standalone_implementation_origins.rs"]
mod standalone_implementation_origins;

#[path = "vehicle_result_inputs.rs"]
mod vehicle_result_inputs;

use p4kx_extraction::{
    Archive, FieldOrigin, Record, SourceUses, SourceValue, SourceValueState, SourcedValue,
};

use self::standalone_implementation_origins::ImplementationOrigins;
use self::vehicle_result_inputs::{known_empty_vehicle, vehicle_inputs};
use super::Capture;
use super::vehicle_source_absence::MissingVehicleSource;
use super::vehicle_stage::PendingVehicle;
use crate::catalog_read::original::{EntryCapture, RecordSubjectKey};
use crate::ship_base::{
    Hull, Mass, MeasurementOrigins, ShipCargoObservation, ShipCargoSource, ShipRead,
    ThresholdOrigins, VehicleKindPath,
};
use crate::{CatalogError, ExportAccountingError, MassBasis, VehicleKind};

#[cfg(test)]
#[path = "vehicle_result_scope_tests.rs"]
mod scope_tests;

/// The direct vehicle measurements and the independently resolved Cargo.
pub(crate) struct ShipAggregateValues {
    pub(crate) vehicle: ShipVehicleValues,
    pub(crate) cargo: ShipCargoSource,
    pub(crate) thresholds: Option<Box<ThresholdOrigins>>,
    pub(crate) measurement_origins: Option<Box<MeasurementOrigins>>,
    pub(crate) physics_mass_origin: Option<FieldOrigin>,
    pub(crate) hull_parts_origin: Option<FieldOrigin>,
    pub(crate) implementation_origins: Option<Box<ImplementationOrigins>>,
    pub(crate) patch_path_origin: Option<Box<FieldOrigin>>,
}

/// The direct vehicle values with their original implementation and Physics evidence.
pub(crate) struct ShipVehicleValues {
    pub(crate) vehicle_kind: SourcedValue<VehicleKind>,
    pub(crate) mass: SourcedValue<f64>,
    pub(crate) mass_basis: SourcedValue<MassBasis>,
    pub(crate) hull_health: SourcedValue<f64>,
    pub(crate) running_gear: SourcedValue<Box<p4kx_assembly::RunningGear>>,
    pub(crate) physics_used: bool,
    pub(crate) missing_source: Option<Box<MissingVehicleSource>>,
}

struct BoundVehicleValues {
    values: ShipVehicleValues,
    selection: FieldOrigin,
}

struct MeasuredVehicle<'read> {
    kind_path: VehicleKindPath,
    kind: Option<VehicleKind>,
    mass: Option<&'read Mass>,
    running_gear: Option<Box<p4kx_assembly::RunningGear>>,
    hull: Option<&'read Hull>,
    physics_used: bool,
}

impl Capture<'_> {
    pub(crate) fn finish_vehicle(
        &self,
        archive: &Archive,
        record: &Record<'_>,
        read: Option<&mut ShipRead>,
        physics_used: bool,
        cargo: ShipCargoObservation<'_, '_>,
    ) -> Result<Option<ShipAggregateValues>, CatalogError> {
        let Some(mut pending) = self.take_vehicle(record, read.is_some())? else {
            return Ok(None);
        };
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let read = read.ok_or(ExportAccountingError::UnobservedFailure)?;
        let base = &mut read.base;
        let measurement = MeasuredVehicle {
            kind_path: VehicleKindPath::of(&base.record_path),
            kind: base.vehicle_kind,
            // Transfer ownership to the sourced cell. Standalone rows move the payload back.
            running_gear: base.running_gear.take(),
            mass: base.mass.as_ref(),
            hull: base.hull.as_ref(),
            physics_used,
        };
        let cargo = cargo.finish(
            &base.cargo,
            &pending.cargo_membership(input, self.cancel.as_ref())?,
        )?;
        let capture = EntryCapture::for_input(input);
        let vehicle = bind_values(&pending, measurement, &capture, archive)?;
        let hull_parts_origin = if self.standalone_loadout && base.hull.is_some() {
            let uses = capture.source_uses();
            let membership = pending.hull.choice.origin(uses);
            Some(uses.origin_with_origins([&vehicle.selection, &membership], true)?)
        } else {
            None
        };
        let implementation_origins = if self.standalone_loadout {
            standalone_implementation_origins::take(
                &mut pending,
                base.implementation.as_ref(),
                &capture,
                archive,
            )?
        } else {
            None
        };
        Ok(Some(ShipAggregateValues {
            vehicle: vehicle.values,
            cargo,
            implementation_origins,
            hull_parts_origin,
            thresholds: pending.thresholds.filter(|_| base.hull.is_some()),
            measurement_origins: pending
                .measurements
                .map(|measured| Box::new(measured.finish(capture.source_uses()))),
            physics_mass_origin: (self.standalone_loadout && physics_used)
                .then(|| pending.operands.physics.origin().clone()),
            patch_path_origin: pending
                .selected
                .and_then(|selected| selected.patch_path_origin),
        }))
    }

    #[cfg(test)]
    pub(crate) fn finish_direct_vehicle(
        &self,
        archive: &Archive,
        record: &Record<'_>,
        measurements: crate::ship_base::VehicleMeasurements,
        physics_used: bool,
    ) -> Result<ShipVehicleValues, CatalogError> {
        let pending = self
            .take_vehicle(record, true)?
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        bind_values(
            &pending,
            MeasuredVehicle {
                kind_path: measurements.path_kind,
                kind: measurements.kind,
                running_gear: measurements.running_gear,
                mass: measurements.mass.as_ref(),
                hull: measurements.hull.as_ref(),
                physics_used,
            },
            &EntryCapture::for_input(input),
            archive,
        )
        .map(|bound| bound.values)
    }

    fn take_vehicle(
        &self,
        record: &Record<'_>,
        ready: bool,
    ) -> Result<Option<PendingVehicle>, CatalogError> {
        self.check_record(record)?;
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let mut state = self.lock()?;
        let pending = state
            .vehicles
            .pending
            .take()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        pending.subject.check_input(input)?;
        if pending.subject.key().map(RecordSubjectKey::index) != Some(record.index()) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        if state.error.is_some() || !ready {
            return Ok(None);
        }
        drop(state);
        if self
            .cancel
            .as_ref()
            .is_some_and(p4kx_extraction::CancelToken::is_cancelled)
        {
            return Err(CatalogError::Cancelled);
        }
        if pending.selected.is_some() != pending.totals_seen {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        Ok(Some(pending))
    }
}

fn bind_values(
    pending: &PendingVehicle,
    measurement: MeasuredVehicle<'_>,
    capture: &EntryCapture<'_>,
    archive: &Archive,
) -> Result<BoundVehicleValues, CatalogError> {
    let MeasuredVehicle {
        kind_path,
        kind,
        mass,
        hull,
        physics_used,
        running_gear,
    } = measurement;
    let uses = capture.source_uses();
    let inputs = vehicle_inputs(pending, capture, archive, physics_used)?;
    let selected_inputs = inputs.origin;
    let membership = pending
        .selected
        .as_ref()
        .map(|selected| selected.membership.origin(uses));
    let common = uses.origin_with_origins(
        std::iter::once(&selected_inputs).chain(membership.as_ref()),
        true,
    )?;
    let vehicle_kind = bind_kind(pending, kind_path, kind, uses, &selected_inputs)?;
    let running_gear = bind_running_gear(pending, uses, &selected_inputs, running_gear)?;
    let mass_choice = pending.mass.choice.origin(uses);
    let hull_values = pending.hull.value.origin(uses);
    let mass_value = bind_mass(pending, mass, uses, &common, &mass_choice, physics_used)?;
    let mass_basis = match mass {
        Some(mass) => {
            let mut origins = vec![&common, &mass_choice];
            if physics_used {
                origins.push(&pending.operands.physics_selector);
            }
            uses.value_with_origins(SourceValue::Present(mass.basis), &origins)?
        }
        None => uses.value_with_origins(empty_basis(mass_value.state()), &[mass_value.origin()])?,
    };
    let hull_health = uses.value_with_origins(
        match hull {
            Some(hull) => SourceValue::Present(hull.health),
            None if unavailable_inputs(pending) => SourceValue::Unreadable,
            None if pending.hull.invalid_number => SourceValue::Invalid,
            None => SourceValue::Absent,
        },
        &[&common, &hull_values],
    )?;
    Ok(BoundVehicleValues {
        values: ShipVehicleValues {
            vehicle_kind,
            mass: mass_value,
            mass_basis,
            hull_health,
            running_gear,
            physics_used,
            missing_source: inputs.missing_source,
        },
        selection: common,
    })
}

fn bind_running_gear(
    pending: &PendingVehicle,
    uses: &SourceUses,
    selected_inputs: &FieldOrigin,
    gear: Option<Box<p4kx_assembly::RunningGear>>,
) -> Result<SourcedValue<Box<p4kx_assembly::RunningGear>>, CatalogError> {
    let missing = if unavailable_inputs(pending) {
        SourceValue::Unreadable
    } else {
        SourceValue::Absent
    };
    if pending
        .selected
        .as_ref()
        .is_some_and(|v| v.gear_fields.is_some())
        != gear.is_some()
    {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let Some(selected) = &pending.selected else {
        return Ok(uses.value_with_origins(missing, &[selected_inputs])?);
    };
    let value = gear.map_or(missing, SourceValue::Present);
    let mut origins = vec![selected_inputs, &selected.rolling];
    origins.extend(selected.gear_fields.as_ref());
    Ok(uses.value_with_origins(value, &origins)?)
}

fn bind_kind(
    pending: &PendingVehicle,
    kind_path: VehicleKindPath,
    kind: Option<VehicleKind>,
    uses: &SourceUses,
    selected_inputs: &FieldOrigin,
) -> Result<SourcedValue<VehicleKind>, CatalogError> {
    if kind_path != pending.kind_path {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let value = kind.map_or(SourceValue::Absent, SourceValue::Present);
    let path = &pending.kind_path_origin;
    if pending.kind_path != VehicleKindPath::Space {
        return Ok(uses.value_with_origins(value, &[path])?);
    }
    let mut origins = vec![path, selected_inputs];
    origins.extend(pending.selected.iter().map(|selected| &selected.rolling));
    Ok(uses.value_with_origins(value, &origins)?)
}

fn bind_mass(
    pending: &PendingVehicle,
    measured: Option<&Mass>,
    uses: &SourceUses,
    common: &FieldOrigin,
    mass_choice: &FieldOrigin,
    physics_used: bool,
) -> Result<SourcedValue<f64>, CatalogError> {
    let physics = &pending.operands.physics;
    if let Some(mass) = measured {
        let mass_values = pending.mass.value.origin(uses);
        let operands = match mass.basis {
            MassBasis::Parts if !physics_used && pending.totals_seen => &mass_values,
            MassBasis::Physics if physics_used => physics.origin(),
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        };
        Ok(uses.value_with_origins(
            SourceValue::Present(mass.kg),
            &[common, mass_choice, operands],
        )?)
    } else {
        let mut state = if unavailable_inputs(pending) {
            SourceValue::Unreadable
        } else if physics_used {
            empty_mass(physics)
        } else {
            SourceValue::Absent
        };
        if matches!(state, SourceValue::Absent) && pending.mass.invalid_number {
            state = SourceValue::Invalid;
        }
        let mut origins = vec![common, mass_choice];
        if physics_used {
            origins.push(&pending.operands.physics_selector);
        }
        Ok(uses.value_with_origins(state, &origins)?)
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "known source states remain explicit beside future non-exhaustive states"
)]
const fn empty_mass(physics: &SourcedValue<f32>) -> SourceValue<f64> {
    match physics.state() {
        SourceValueState::Present | SourceValueState::Absent | SourceValueState::Null => {
            SourceValue::Absent
        }
        SourceValueState::Unreadable => SourceValue::Unreadable,
        SourceValueState::Unsupported => SourceValue::Unsupported,
        SourceValueState::Invalid => SourceValue::Invalid,
        _ => SourceValue::Unsupported,
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "known source states remain explicit beside future non-exhaustive states"
)]
const fn empty_basis(state: SourceValueState) -> SourceValue<MassBasis> {
    match state {
        SourceValueState::Absent => SourceValue::Absent,
        SourceValueState::Null => SourceValue::Null,
        SourceValueState::Unreadable => SourceValue::Unreadable,
        SourceValueState::Invalid => SourceValue::Invalid,
        SourceValueState::Present | SourceValueState::Unsupported => SourceValue::Unsupported,
        _ => SourceValue::Unsupported,
    }
}

fn unavailable_inputs(pending: &PendingVehicle) -> bool {
    pending.selected.as_ref().map_or_else(
        || !known_empty_vehicle(pending),
        |selected| selected.unavailable_inputs,
    )
}
