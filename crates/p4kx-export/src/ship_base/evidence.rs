// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{
    FieldOrigin, FieldOrigins, FieldPath, SourceUseRef, SourceUses, SourceValueState, SourcedValue,
};
use serde::Serialize;

use super::{ShipBase, ShipBaseError, VehicleKind};
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::loadout::ledger::{LoadoutPlacementOrigins, ShipAggregateValues};
use crate::{CatalogError, ExportAccountingError, Playability};

/// Physical identity and observed field evidence of one standalone vehicle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShipBaseEvidence {
    record_index: u32,
    vehicle_kind_state: SourceValueState,
    playability: SourcedValue<Playability>,
    field_origins: FieldOrigins,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    field_read_attempts: BTreeMap<FieldPath, SourceUseRef>,
}

impl ShipBaseEvidence {
    pub(crate) fn collect(
        ship: &ShipBase,
        header: &CanonicalRecordHeader<'_>,
        kind: &SourcedValue<VehicleKind>,
        size: &SourcedValue<i64>,
        playability: SourcedValue<Playability>,
        values: &ShipAggregateValues,
        uses: &SourceUses,
    ) -> Result<Self, ShipBaseError> {
        if header.guid().value() != Some(&ship.guid)
            || header.class_name().value().copied() != Some(ship.class_name.as_str())
            || header.record_path().value().copied() != Some(ship.record_path.as_str())
            || kind.value().copied() != ship.vehicle_kind
            || size.value().copied() != ship.size.as_ref().map(|size| size.value)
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
        let size_path = if ship.size.is_some() {
            "/size/value"
        } else {
            "/size"
        };
        insert(&mut field_origins, size_path, size.origin())?;
        aggregate_origins(ship, values, uses, &mut field_origins)?;
        Ok(Self {
            record_index,
            vehicle_kind_state: kind.state(),
            playability,
            field_origins,
            field_read_attempts: BTreeMap::new(),
        })
    }

    pub(crate) fn retain_loadout_origins(
        &mut self,
        entry_count: usize,
        origins: Vec<LoadoutPlacementOrigins>,
    ) -> Result<(), ShipBaseError> {
        if origins.len() != entry_count {
            return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
        }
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
                    self.field_read_attempts.insert(path.clone(), attempt);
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
        Ok(())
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

    /// Borrows failed source reads at their exact field paths.
    #[must_use]
    pub const fn field_read_attempts(&self) -> &BTreeMap<FieldPath, SourceUseRef> {
        &self.field_read_attempts
    }

    pub(super) fn references(&self) -> impl Iterator<Item = &SourceUseRef> {
        self.field_origins
            .iter()
            .map(|(_, origin)| origin)
            .chain(std::iter::once(self.playability.origin()))
            .flat_map(FieldOrigin::source_uses_refs)
            .chain(self.field_read_attempts.values())
    }
}

fn aggregate_origins(
    ship: &ShipBase,
    values: &ShipAggregateValues,
    uses: &SourceUses,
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
    } else {
        insert(fields, "/mass", vehicle.mass.origin())?;
    }
    let hull = if ship.hull.is_some() {
        "/hull/health"
    } else {
        "/hull"
    };
    insert(fields, hull, vehicle.hull_health.origin())?;
    insert(fields, "/cargo/scu", values.cargo.scu().origin())?;
    insert(
        fields,
        "/cargo/gridsWithIssue",
        values.cargo.grids_with_issue().origin(),
    )?;
    for (index, mount) in values.cargo.mounts().iter().enumerate() {
        let origin = uses.origin_with_origins(
            [
                mount.position().origin(),
                mount.storage().origin(),
                mount.capacity_scu().origin(),
            ],
            true,
        )?;
        insert(fields, &format!("/cargo/grids/{index}/scu"), &origin)?;
    }
    Ok(())
}

fn insert(
    fields: &mut FieldOrigins,
    path: &str,
    origin: &FieldOrigin,
) -> Result<(), ShipBaseError> {
    Ok(fields.insert(FieldPath::parse(path)?, origin.clone())?)
}
