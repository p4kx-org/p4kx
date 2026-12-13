// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{Component, ComponentKey};
use super::number::Number;
use crate::catalog_queries::equipment::ship_systems::{
    QuantumBoost, QuantumDrive, QuantumHeat, QuantumProfile,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::resource_number::ResourceNumber;

const PATH: &str = "configurations.quantumDrives";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_quantum_drives(CatalogRecordSelection::All, cancel, |snapshot| {
        completeness::inventory(PATH, snapshot.availability(), snapshot.coverage())?;
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        for source in snapshot.rows() {
            rows.append(&Drive::read(source)?)?;
        }
        let rows = rows.finish(snapshot.availability())?;
        completeness::rows(PATH, snapshot.rows().len(), rows.len())?;
        Ok(rows)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Drive<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    fuel_requirement: Cell<Number<'read>>,
    jump_range: Cell<Number<'read>>,
    standard: Cell<Profile<'read>>,
    spline: Cell<Profile<'read>>,
    heat: Cell<Heat<'read>>,
    boost: Cell<BoostProfile<'read>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Profile<'read> {
    drive_speed: Cell<Number<'read>>,
    cooldown_time: Cell<Number<'read>>,
    spool_up_time: Cell<Number<'read>>,
    stage_one_accel_rate: Cell<Number<'read>>,
    stage_two_accel_rate: Cell<Number<'read>>,
    engage_speed: Cell<Number<'read>>,
    calibration_rate: Cell<Number<'read>>,
    min_calibration_requirement: Cell<Number<'read>>,
    max_calibration_requirement: Cell<Number<'read>>,
    calibration_process_angle_limit: Cell<Number<'read>>,
    calibration_warning_angle_limit: Cell<Number<'read>>,
    calibration_delay_in_seconds: Cell<Number<'read>>,
}

impl<'read> Drive<'read> {
    fn read(source: &'read QuantumDrive<'_>) -> Result<Self, ReducedError> {
        ComponentKey::read(source.owner(), PATH)?;
        Ok(Self {
            owner: source.owner().into(),
            fuel_requirement: quantity(source.fuel_requirement())?,
            jump_range: quantity(source.jump_range())?,
            standard: completeness::cell(PATH, source.standard())?.try_map(Profile::read)?,
            spline: completeness::cell(PATH, source.spline())?.try_map(Profile::read)?,
            heat: completeness::cell(PATH, source.heat())?.try_map(Heat::read)?,
            boost: completeness::cell(PATH, source.boost())?.try_map(BoostProfile::read)?,
        })
    }
}

impl<'read> Profile<'read> {
    fn read(source: &'read QuantumProfile<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            drive_speed: quantity(source.drive_speed())?,
            cooldown_time: quantity(source.cooldown_time())?,
            spool_up_time: quantity(source.spool_up_time())?,
            stage_one_accel_rate: quantity(source.stage_one_accel_rate())?,
            stage_two_accel_rate: quantity(source.stage_two_accel_rate())?,
            engage_speed: quantity(source.engage_speed())?,
            calibration_rate: quantity(source.calibration_rate())?,
            min_calibration_requirement: quantity(source.min_calibration_requirement())?,
            max_calibration_requirement: quantity(source.max_calibration_requirement())?,
            calibration_process_angle_limit: quantity(source.calibration_process_angle_limit())?,
            calibration_warning_angle_limit: quantity(source.calibration_warning_angle_limit())?,
            calibration_delay_in_seconds: quantity(source.calibration_delay_in_seconds())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Heat<'read> {
    #[serde(rename = "preRampUpThermalEnergyDraw")]
    pre_ramp_up: Cell<Number<'read>>,
    #[serde(rename = "rampUpThermalEnergyDraw")]
    ramp_up: Cell<Number<'read>>,
    #[serde(rename = "inFlightThermalEnergyDraw")]
    in_flight: Cell<Number<'read>>,
    #[serde(rename = "rampDownThermalEnergyDraw")]
    ramp_down: Cell<Number<'read>>,
    #[serde(rename = "postRampDownThermalEnergyDraw")]
    post_ramp_down: Cell<Number<'read>>,
}

impl<'read> Heat<'read> {
    fn read(source: &'read QuantumHeat<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            pre_ramp_up: quantity(source.pre_ramp_up_thermal_energy_draw())?,
            ramp_up: quantity(source.ramp_up_thermal_energy_draw())?,
            in_flight: quantity(source.in_flight_thermal_energy_draw())?,
            ramp_down: quantity(source.ramp_down_thermal_energy_draw())?,
            post_ramp_down: quantity(source.post_ramp_down_thermal_energy_draw())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoostProfile<'read> {
    max_boost_speed: Cell<Number<'read>>,
    time_to_max_boost_speed: Cell<Number<'read>>,
    boost_use_time: Cell<Number<'read>>,
    boost_recharge_time: Cell<Number<'read>>,
    stop_time: Cell<Number<'read>>,
    min_jump_distance: Cell<Number<'read>>,
    ifcs_handover_down_time: Cell<Number<'read>>,
    ifcs_handover_respool_time: Cell<Number<'read>>,
}

impl<'read> BoostProfile<'read> {
    fn read(source: &'read QuantumBoost<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            max_boost_speed: quantity(source.max_boost_speed())?,
            time_to_max_boost_speed: quantity(source.time_to_max_boost_speed())?,
            boost_use_time: quantity(source.boost_use_time())?,
            boost_recharge_time: quantity(source.boost_recharge_time())?,
            stop_time: quantity(source.stop_time())?,
            min_jump_distance: quantity(source.min_jump_distance())?,
            ifcs_handover_down_time: quantity(source.ifcs_handover_down_time())?,
            ifcs_handover_respool_time: quantity(source.ifcs_handover_respool_time())?,
        })
    }
}

fn quantity(source: &SourcedValue<ResourceNumber>) -> Result<Cell<Number<'_>>, ReducedError> {
    Ok(completeness::cell(PATH, source)?.map(Number::from))
}
