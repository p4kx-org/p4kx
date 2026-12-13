// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::VehicleThresholdKind;
use p4kx_extraction::{FieldOrigin, FieldOrigins, FieldPath};

use super::{Hull, ShipBaseError};
use crate::{CatalogError, ExportAccountingError};

#[derive(Default)]
pub(crate) struct ThresholdOrigins {
    destruction: Vec<ThresholdFieldOrigins>,
    detach: Vec<ThresholdFieldOrigins>,
}

pub(crate) struct ThresholdFieldOrigins {
    pub(crate) part: FieldOrigin,
    pub(crate) health: FieldOrigin,
    pub(crate) damage: FieldOrigin,
    pub(crate) origin: FieldOrigin,
}

impl ThresholdOrigins {
    pub(crate) fn push(
        &mut self,
        kind: VehicleThresholdKind,
        ordinal: usize,
        origins: ThresholdFieldOrigins,
    ) -> Result<(), CatalogError> {
        let fields = match kind {
            VehicleThresholdKind::Destruction => &mut self.destruction,
            VehicleThresholdKind::Detach => &mut self.detach,
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        };
        if ordinal != fields.len() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        fields.push(origins);
        Ok(())
    }
}

pub(super) fn retain(
    hull: Option<&Hull>,
    origins: Option<&ThresholdOrigins>,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    let Some(hull) = hull else {
        return Ok(());
    };
    let origins = origins.map_or([&[][..], &[][..]], |origins| {
        [origins.destruction.as_slice(), origins.detach.as_slice()]
    });
    for ((path, count), captured) in [
        ("/hull/destruction", hull.destruction.len()),
        ("/hull/detach", hull.detach.len()),
    ]
    .into_iter()
    .zip(origins)
    {
        if count != captured.len() {
            return Err(CatalogError::from(ExportAccountingError::MissingFieldInspection).into());
        }
        let path = FieldPath::parse(path)?;
        for (index, threshold) in captured.iter().enumerate() {
            let mut element = path.clone();
            element.push_index(index)?;
            for (name, origin) in [
                ("part", &threshold.part),
                ("health", &threshold.health),
                ("damage", &threshold.damage),
                ("origin", &threshold.origin),
            ] {
                let mut field = element.clone();
                field.push_field(name)?;
                fields.insert(field, origin.clone())?;
            }
        }
    }
    Ok(())
}
