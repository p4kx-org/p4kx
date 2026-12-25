// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{
    FieldOrigin, FieldOrigins, FieldPath, FieldPathPool, SourceUseRef, SourceUses,
    SourceValueState, SourcedValue,
};
use serde::Serialize;

use super::{CargoByUse, ShipBase, ShipBaseError, ShipCargoSource, VehicleKind, cargo_evidence};
use crate::canonical_record_header::CanonicalRecordHeader;

use crate::loadout::ledger::{LoadoutPlacementOrigins, ShipAggregateValues};
use crate::{CatalogError, ExportAccountingError, Playability};

pub(crate) struct ShipSize {
    pub(crate) measure: SourcedValue<i64>,
    pub(crate) source: Option<SizeSourceOrigins>,
}

pub(crate) struct SizeSourceOrigins {
    pub(crate) file: FieldOrigin,
    pub(crate) descriptor: FieldOrigin,
}

/// Physical identity and observed field evidence of one standalone vehicle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShipBaseEvidence {
    record_index: u32,
    vehicle_kind_state: SourceValueState,
    running_gear_state: SourceValueState,
    playability: SourcedValue<Playability>,
    cargo_by_use: CargoByUse,
    field_origins: FieldOrigins,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    field_read_attempts: BTreeMap<FieldPath, Vec<SourceUseRef>>,
}

impl ShipBaseEvidence {
    pub(crate) fn collect(
        ship: &ShipBase,
        header: &CanonicalRecordHeader<'_>,
        kind: &SourcedValue<VehicleKind>,
        size: &ShipSize,
        playability: SourcedValue<Playability>,
        values: &ShipAggregateValues,
    ) -> Result<Self, ShipBaseError> {
        if header.guid().value() != Some(&ship.guid)
            || header.class_name().value().copied() != Some(ship.class_name.as_str())
            || header.record_path().value().copied() != Some(ship.record_path.as_str())
            || kind.value().copied() != ship.vehicle_kind
            || size.measure.value().copied() != ship.size.as_ref().map(|value| value.value)
        {
            return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
        }
        let record_index = header
            .record_index()
            .value()
            .copied()
            .ok_or_else(|| CatalogError::from(ExportAccountingError::MissingFieldInspection))?;
        let mut field_origins = FieldOrigins::new();
        for (path, origin) in [
            ("/recordIndex", header.record_index().origin()),
            ("/guid", header.guid.origin()),
            ("/className", header.class_name().origin()),
            ("/recordPath", header.record_path().origin()),
            ("/vehicleKind", kind.origin()),
            ("/vehicleKindState", kind.origin()),
        ] {
            insert(&mut field_origins, path, origin)?;
        }
        running_gear_origins(values, &mut field_origins)?;
        match (&ship.size, &size.source) {
            (Some(_), Some(source)) => {
                insert(&mut field_origins, "/size/value", size.measure.origin())?;
                insert(&mut field_origins, "/size/source/file", &source.file)?;
                insert(&mut field_origins, "/size/source/kind", &source.descriptor)?;
                insert(&mut field_origins, "/size/source/field", &source.descriptor)?;
            }
            (None, None) => insert(&mut field_origins, "/size", size.measure.origin())?,
            _ => {
                return Err(
                    CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into(),
                );
            }
        }
        aggregate_origins(ship, values, &mut field_origins)?;
        super::measurement_evidence::retain(ship, values, header, &mut field_origins)?;
        super::threshold_evidence::retain(
            ship.hull.as_ref(),
            values.thresholds.as_deref(),
            &mut field_origins,
        )?;
        Ok(Self {
            record_index,
            vehicle_kind_state: kind.state(),
            running_gear_state: values.vehicle.running_gear.state(),
            playability,
            cargo_by_use: values.cargo.by_use().clone(),
            field_origins,
            field_read_attempts: BTreeMap::new(),
        })
    }

    pub(crate) fn retain_loadout_origins(
        &mut self,
        ship: &ShipBase,
        cargo: &ShipCargoSource,
        origins: Vec<LoadoutPlacementOrigins>,
        uses: &SourceUses,
    ) -> Result<(), ShipBaseError> {
        if origins.len() != ship.loadout.len() {
            return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
        }
        cargo_evidence::retain(
            ship,
            cargo,
            &origins,
            uses,
            &mut self.field_origins,
            &mut self.field_read_attempts,
        )?;
        for (index, origin) in origins.into_iter().enumerate() {
            let fields = [
                ("port", Some(origin.port)),
                ("guid", Some(origin.guid)),
                ("className", Some(origin.class_name)),
                ("dockedVehicle", origin.docked_vehicle),
                ("origin", origin.origin),
            ];
            let supplier = origin.supplied_by.into_iter().flat_map(|source| {
                [
                    ("suppliedBy/file", Some(source.file)),
                    ("suppliedBy/kind", Some(source.declaration.clone())),
                    ("suppliedBy/field", Some(source.declaration)),
                ]
            });
            if let Some(outcome) = origin.unresolved {
                let path = FieldPath::parse(&format!("/loadout/{index}/unresolved"))?;
                if let Some(attempt) = outcome.read_attempt {
                    self.field_read_attempts
                        .entry(path.clone())
                        .or_default()
                        .push(attempt);
                }
                self.field_origins.insert(path, outcome.origin)?;
            }
            for (field, origin) in fields.into_iter().chain(supplier) {
                if let Some(origin) = origin {
                    let path = FieldPath::parse(&format!("/loadout/{index}/{field}"))?;
                    self.field_origins.insert(path, origin)?;
                }
            }
        }
        for attempts in self.field_read_attempts.values_mut() {
            attempts.sort_unstable();
            attempts.dedup();
            uses.verify_attempted_uses(attempts)?;
        }
        Ok(())
    }

    pub(crate) fn compact_paths(&mut self, pool: &mut FieldPathPool) {
        pool.compact(&mut self.field_origins);
    }

    /// Returns the original physical position within the originating Build.
    #[must_use]
    pub const fn record_index(&self) -> u32 {
        self.record_index
    }

    /// Returns the observed result state of the existing nullable vehicle kind.
    #[must_use]
    pub const fn vehicle_kind_state(&self) -> SourceValueState {
        self.vehicle_kind_state
    }

    /// Returns the state of the grouped wheel settings.
    #[must_use]
    pub const fn running_gear_state(&self) -> SourceValueState {
        self.running_gear_state
    }

    /// Borrows the cargo capacities by storage role.
    #[must_use]
    pub const fn cargo_by_use(&self) -> &CargoByUse {
        &self.cargo_by_use
    }

    /// Borrows the canonical sourced playability decision.
    #[must_use]
    pub const fn playability(&self) -> &SourcedValue<Playability> {
        &self.playability
    }

    /// Borrows the origins at exact paths relative to this standalone row.
    #[must_use]
    pub const fn field_origins(&self) -> &FieldOrigins {
        &self.field_origins
    }

    /// Borrows the distinct failed source reads at each affected field path.
    #[must_use]
    pub const fn field_read_attempts(&self) -> &BTreeMap<FieldPath, Vec<SourceUseRef>> {
        &self.field_read_attempts
    }

    pub(super) fn origins(&self) -> impl Iterator<Item = &FieldOrigin> {
        self.field_origins
            .iter()
            .map(|(_, origin)| origin)
            .chain(std::iter::once(self.playability.origin()))
            .chain(self.cargo_by_use.origins())
    }

    pub(super) fn attempts(&self) -> impl Iterator<Item = &SourceUseRef> {
        self.field_read_attempts.values().flatten()
    }
}

fn running_gear_origins(
    values: &ShipAggregateValues,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    let vehicle = &values.vehicle;
    insert(fields, "/runningGear", vehicle.running_gear.origin())?;
    insert(fields, "/runningGearState", vehicle.running_gear.origin())?;
    for (path, origin) in vehicle.running_gear_origins.iter() {
        insert(fields, &format!("/runningGear{}", path.as_str()), origin)?;
    }
    Ok(())
}

fn aggregate_origins(
    ship: &ShipBase,
    values: &ShipAggregateValues,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    let vehicle = &values.vehicle;
    let grids_with_issue = u64::try_from(ship.cargo.grids_with_issue)
        .map_err(|_| CatalogError::from(ExportAccountingError::CounterOverflow))?;
    if ship.mass.as_ref().map(|mass| mass.kg) != vehicle.mass.value().copied()
        || ship.mass.as_ref().map(|mass| mass.basis) != vehicle.mass_basis.value().copied()
        || ship.hull.as_ref().map(|hull| hull.health) != vehicle.hull_health.value().copied()
        || ship.cargo.scu != values.cargo.scu().value().copied()
        || values.cargo.grids_with_issue().value() != Some(&grids_with_issue)
    {
        return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
    }
    if let Some(origins) = &values.implementation_origins {
        insert(fields, "/implementation/file", &origins.file)?;
        insert(
            fields,
            "/implementation/modification",
            &origins.modification,
        )?;
    }
    if let Some(origin) = &values.patch_path_origin {
        if ship
            .implementation
            .as_ref()
            .is_none_or(|implementation| implementation.patch_file.is_none())
        {
            return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
        }
        insert(fields, "/implementation/patchFile", origin)?;
    }
    if ship.mass.is_some() {
        insert(fields, "/mass/kg", vehicle.mass.origin())?;
        insert(fields, "/mass/basis", vehicle.mass_basis.origin())?;
        insert(fields, "/mass/parts", vehicle.mass_basis.origin())?;
    } else {
        insert(fields, "/mass", vehicle.mass.origin())?;
    }
    let hull = if ship.hull.is_some() {
        "/hull/health"
    } else {
        "/hull"
    };
    insert(fields, hull, vehicle.hull_health.origin())?;
    if ship.hull.is_some() {
        let origin = values
            .hull_parts_origin
            .as_ref()
            .ok_or_else(|| CatalogError::from(ExportAccountingError::MissingFieldInspection))?;
        insert(fields, "/hull/parts", origin)?;
    }
    insert(fields, "/cargo/scu", values.cargo.scu().origin())?;
    insert(
        fields,
        "/cargo/gridsWithIssue",
        values.cargo.grids_with_issue().origin(),
    )?;
    Ok(())
}

fn insert(
    fields: &mut FieldOrigins,
    path: &str,
    origin: &FieldOrigin,
) -> Result<(), ShipBaseError> {
    Ok(fields.insert(FieldPath::parse(path)?, origin.clone())?)
}
