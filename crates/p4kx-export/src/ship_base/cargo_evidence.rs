// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{
    FieldOrigin, FieldOrigins, FieldPath, SharedFieldOrigin, SourceUseRef, SourceUses,
};

use super::cargo::cargo_geometry_origin::DimensionsOrigin;
use super::{
    CargoGrid, LoadoutPort, ShipBase, ShipBaseError, ShipCargoMountSource, ShipCargoSource,
};
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::LoadoutPlacementOrigins;
use crate::{CatalogError, ExportAccountingError};

pub(super) fn retain(
    ship: &ShipBase,
    cargo: &ShipCargoSource,
    placements: &[LoadoutPlacementOrigins],
    uses: &SourceUses,
    fields: &mut FieldOrigins,
    attempts: &mut BTreeMap<FieldPath, Vec<SourceUseRef>>,
) -> Result<(), ShipBaseError> {
    let grids = &ship.cargo.grids;
    let cells = cargo
        .geometry_inputs()
        .ok_or_else(|| CatalogError::from(ExportAccountingError::UnobservedFailure))?;
    if grids.len() != cargo.mounts().len()
        || cells.visited > grids.len()
        || (ship.cargo.cells.is_some() && cells.visited != grids.len())
    {
        return Err(conflicting().into());
    }
    let mut total_cells = Vec::new();
    let mut total_attempts = cells.admission_attempts.clone();
    let mut grid_placements =
        placements
            .iter()
            .zip(&ship.loadout)
            .filter_map(|(placement, entry)| {
                placement
                    .cargo_grid_selection
                    .as_ref()
                    .map(|selection| (placement, entry, selection))
            });
    for (index, (grid, mount)) in grids.iter().zip(cargo.mounts()).enumerate() {
        let (placement, entry, selection) = grid_placements.next().ok_or_else(conflicting)?;
        check_match(grid, mount, entry)?;
        let observed = GridEvidence {
            uses,
            mount,
            placement,
            selection,
        };
        observed.retain(index, fields)?;
        observed.retain_attempts(index, attempts, &mut total_attempts)?;
        observed.add_cells_inputs(index < cells.visited, &mut total_cells);
    }
    if grid_placements.next().is_some() {
        return Err(conflicting().into());
    }
    if !total_attempts.is_empty() {
        for path in ["/cargo/scu", "/cargo/gridsWithIssue", "/cargo/cells"] {
            attempts
                .entry(FieldPath::parse(path)?)
                .or_default()
                .extend_from_slice(&total_attempts);
        }
    }
    let origin = uses.origin_with_shared_origins(&cells.membership, total_cells, true)?;
    fields.insert(FieldPath::parse("/cargo/cells")?, origin)?;
    Ok(())
}

struct GridEvidence<'read> {
    uses: &'read SourceUses,
    mount: &'read ShipCargoMountSource,
    placement: &'read LoadoutPlacementOrigins,
    selection: &'read FieldOrigin,
}

impl<'read> GridEvidence<'read> {
    fn retain(&self, index: usize, fields: &mut FieldOrigins) -> Result<(), ShipBaseError> {
        let uses = self.uses;
        let mount = self.mount;
        let guid = mount.attachment().target_guid();
        let container = mount
            .container_origin()
            .ok_or_else(|| CatalogError::from(ExportAccountingError::UnobservedFailure))?;
        let position =
            uses.shared_origin_with_origins([mount.position().origin(), self.selection], true)?;
        let identity = uses.origin_with_shared_origins(&position, [guid.origin()], true)?;
        let selection = uses.shared_origin_with_origins([self.selection], true)?;
        let class =
            uses.origin_with_shared_origins(&selection, [&self.placement.class_name], true)?;
        let port = uses.origin_with_shared_origins(&selection, [&self.placement.port], true)?;
        let container = uses.origin_with_shared_origins(&selection, [container], true)?;
        let capacity = self.for_container(&position, mount.capacity_scu().origin())?;
        for (field, origin) in [
            ("guid", identity),
            ("className", class),
            ("port", port),
            ("container", container),
            ("scu", capacity.clone()),
        ] {
            fields.insert(grid_path(index, field)?, origin)?;
        }
        self.retain_geometry(index, &position, &capacity, fields)?;
        self.retain_results(index, &position, &capacity, fields)
    }

    fn retain_results(
        &self,
        index: usize,
        position: &SharedFieldOrigin,
        capacity: &FieldOrigin,
        fields: &mut FieldOrigins,
    ) -> Result<(), ShipBaseError> {
        if let Some(geometry) = self.mount.geometry() {
            if let Some(descriptor) = &geometry.descriptor {
                for (field, origin) in [
                    ("source/file", &descriptor.file),
                    ("source/kind", &geometry.capacity_validity),
                    ("source/field", &descriptor.field),
                ] {
                    fields.insert(
                        grid_path(index, field)?,
                        self.for_container(position, origin)?,
                    )?;
                }
            } else {
                fields.insert(
                    grid_path(index, "source")?,
                    self.for_container(position, &geometry.capacity_validity)?,
                )?;
            }
            let issue = geometry
                .issue
                .as_ref()
                .unwrap_or(&geometry.capacity_validity);
            fields.insert(
                grid_path(index, "issue")?,
                self.for_container(position, issue)?,
            )?;
        } else if let Some(unavailable) = self.mount.unavailable() {
            fields.insert(
                grid_path(index, "source")?,
                self.for_container(position, &unavailable.source)?,
            )?;
            fields.insert(
                grid_path(index, "issue")?,
                self.for_container(position, &unavailable.issue)?,
            )?;
        } else {
            for field in ["source", "issue"] {
                fields.insert(grid_path(index, field)?, capacity.clone())?;
            }
        }
        Ok(())
    }

    fn retain_attempts(
        &self,
        index: usize,
        fields: &mut BTreeMap<FieldPath, Vec<SourceUseRef>>,
        aggregate: &mut Vec<SourceUseRef>,
    ) -> Result<(), ShipBaseError> {
        let attempts = self.mount.read_attempts();
        let admission = self.mount.admission_attempts();
        let storage = self.mount.storage_attempts();
        let dimensions: &[&str] =
            if self.mount.geometry().is_some_and(|geometry| {
                matches!(&geometry.dimensions, DimensionsOrigin::Open { .. })
            }) {
                &["dimensions/0", "dimensions/1", "dimensions/2"]
            } else {
                &["dimensions"]
            };
        let source: &[&str] = if has_descriptor(self.mount) {
            &["source/file", "source/kind", "source/field"]
        } else {
            &["source"]
        };
        let fields_to_retain: &[(&[&str], &[SourceUseRef])] = &[
            (
                &[
                    "guid",
                    "className",
                    "port",
                    "container",
                    "scu",
                    "shape",
                    "cells",
                    "issue",
                ],
                admission,
            ),
            (&["container", "scu", "shape", "cells", "issue"], storage),
            (dimensions, admission),
            (dimensions, storage),
            (source, admission),
            (source, storage),
            (source, attempts.capacity),
            (&["scu", "shape", "issue"], attempts.capacity),
            (&["dimensions", "cells"], attempts.geometry),
        ];
        for &(fields_to_retain, references) in fields_to_retain {
            if !references.is_empty() {
                for &field in fields_to_retain {
                    fields
                        .entry(grid_path(index, field)?)
                        .or_default()
                        .extend_from_slice(references);
                }
            }
        }
        aggregate.extend_from_slice(admission);
        aggregate.extend_from_slice(storage);
        aggregate.extend_from_slice(attempts.capacity);
        Ok(())
    }

    fn retain_geometry(
        &self,
        index: usize,
        position: &SharedFieldOrigin,
        unavailable: &FieldOrigin,
        fields: &mut FieldOrigins,
    ) -> Result<(), ShipBaseError> {
        let Some(geometry) = self.mount.geometry() else {
            for field in ["shape", "dimensions", "cells"] {
                fields.insert(grid_path(index, field)?, unavailable.clone())?;
            }
            return Ok(());
        };
        fields.insert(
            grid_path(index, "shape")?,
            self.for_container(position, &geometry.shape)?,
        )?;
        let cells = match &geometry.dimensions {
            DimensionsOrigin::Open { axes, cells } => {
                for (axis, origin) in axes.iter().enumerate() {
                    fields.insert(
                        grid_path(index, &format!("dimensions/{axis}"))?,
                        self.for_container(position, origin)?,
                    )?;
                }
                self.for_container(position, cells)?
            }
            DimensionsOrigin::Unavailable { origin, .. } => {
                let origin = self.for_container(position, origin)?;
                fields.insert(grid_path(index, "dimensions")?, origin.clone())?;
                origin
            }
        };
        fields.insert(grid_path(index, "cells")?, cells)?;
        Ok(())
    }

    fn add_cells_inputs(&self, consumed: bool, inputs: &mut Vec<&'read FieldOrigin>) {
        let mount = self.mount;
        let branch = mount.geometry().map_or_else(
            || mount.capacity_scu().origin(),
            |geometry| &geometry.capacity_validity,
        );
        inputs.extend([self.selection, mount.storage().origin(), branch]);
        if consumed
            && let Some(geometry) = mount.geometry()
            && let DimensionsOrigin::Open { cells, .. } = &geometry.dimensions
        {
            inputs.push(cells);
        }
    }

    fn for_container(
        &self,
        position: &SharedFieldOrigin,
        operand: &FieldOrigin,
    ) -> Result<FieldOrigin, CatalogError> {
        Ok(self.uses.origin_with_shared_origins(
            position,
            [self.mount.storage().origin(), operand],
            true,
        )?)
    }
}

fn grid_path(index: usize, field: &str) -> Result<FieldPath, ShipBaseError> {
    Ok(FieldPath::parse(&format!("/cargo/grids/{index}/{field}"))?)
}

#[must_use]
fn has_descriptor(mount: &ShipCargoMountSource) -> bool {
    mount
        .geometry()
        .is_some_and(|geometry| geometry.descriptor.is_some())
}

fn check_match(
    grid: &CargoGrid,
    mount: &ShipCargoMountSource,
    entry: &LoadoutPort,
) -> Result<(), CatalogError> {
    if grid.port != entry.port
        || grid.port != mount.port_path()
        || entry.class_name.as_deref() != Some(grid.class_name.as_str())
        || entry.guid != Some(grid.guid)
        || mount.attachment().target_guid().value() != Some(&CatalogGuid(grid.guid))
        || mount.storage().value().copied().map(CatalogGuid::get) != grid.container
        || has_descriptor(mount) != grid.source.is_some()
    {
        return Err(conflicting());
    }
    Ok(())
}

fn conflicting() -> CatalogError {
    ExportAccountingError::ConflictingSourceDatum.into()
}
