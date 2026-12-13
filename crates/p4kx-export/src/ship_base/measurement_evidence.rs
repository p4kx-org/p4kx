// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, FieldOrigins, FieldPath};

use super::{Hull, Mass, MassBasis, ShipBase, ShipBaseError, SourceKind, SourceShare};
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::loadout::ledger::ShipAggregateValues;
use crate::{CatalogError, ExportAccountingError};

#[derive(Default)]
pub(crate) struct MeasurementOrigins {
    pub(crate) mass: MetricOrigins,
    pub(crate) hull: MetricOrigins,
}

#[derive(Default)]
pub(crate) struct MetricOrigins {
    pub(crate) sources: Vec<ShareOrigins>,
    pub(crate) unreadable: Vec<DiagnosticOrigins>,
    pub(crate) partial: Vec<DiagnosticOrigins>,
    pub(crate) cleaned: Option<(usize, FieldOrigin)>,
}

pub(crate) struct ShareOrigins {
    pub(crate) kind: SourceKind,
    pub(crate) count: usize,
    pub(crate) descriptor: FieldOrigin,
    pub(crate) contribution: FieldOrigin,
}

pub(crate) struct DiagnosticOrigins {
    pub(crate) part: FieldOrigin,
    pub(crate) attribute: FieldOrigin,
    pub(crate) raw: FieldOrigin,
    pub(crate) read: Option<FieldOrigin>,
}

pub(super) fn retain(
    ship: &ShipBase,
    values: &ShipAggregateValues,
    header: &CanonicalRecordHeader<'_>,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    let measured = values.measurement_origins.as_deref();
    retain_mass(
        ship.mass.as_ref(),
        measured.map(|evidence| &evidence.mass),
        values.physics_mass_origin.as_ref(),
        header,
        fields,
    )?;
    retain_hull(
        ship.hull.as_ref(),
        measured.map(|evidence| &evidence.hull),
        fields,
    )
}

fn retain_mass(
    mass: Option<&Mass>,
    measured: Option<&MetricOrigins>,
    physics: Option<&FieldOrigin>,
    header: &CanonicalRecordHeader<'_>,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    let Some(mass) = mass else {
        return Ok(());
    };
    let default = MetricOrigins::default();
    let measured = measured.unwrap_or(&default);
    match mass.basis {
        MassBasis::Parts => shares("/mass/sources", &mass.sources, &measured.sources, fields)?,
        MassBasis::Physics => {
            let [source] = mass.sources.as_slice() else {
                return Err(missing());
            };
            let physics = physics.ok_or_else(missing)?;
            if source.source.kind != SourceKind::Record
                || source.values != 1
                || header.record_path().value().copied() != Some(source.source.file.as_str())
            {
                return Err(missing());
            }
            let path = FieldPath::parse("/mass/sources/0")?;
            members(
                &path,
                [
                    ("kind", physics),
                    ("file", header.record_path().origin()),
                    ("field", physics),
                    ("values", physics),
                ],
                fields,
            )?;
        }
    }
    diagnostics(
        "/mass/unreadable",
        mass.unreadable.len(),
        &measured.unreadable,
        false,
        fields,
    )?;
    if mass.basis == MassBasis::Parts {
        diagnostics(
            "/mass/partial",
            mass.partial.len(),
            &measured.partial,
            true,
            fields,
        )?;
        cleaned(
            "/mass/cleaned",
            mass.cleaned,
            measured.cleaned.as_ref(),
            fields,
        )?;
    }
    Ok(())
}

fn retain_hull(
    hull: Option<&Hull>,
    measured: Option<&MetricOrigins>,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    let Some(hull) = hull else {
        return Ok(());
    };
    let measured = measured.ok_or_else(missing)?;
    shares("/hull/sources", &hull.sources, &measured.sources, fields)?;
    diagnostics(
        "/hull/unreadable",
        hull.unreadable.len(),
        &measured.unreadable,
        false,
        fields,
    )?;
    diagnostics(
        "/hull/partial",
        hull.partial.len(),
        &measured.partial,
        true,
        fields,
    )?;
    cleaned(
        "/hull/cleaned",
        hull.cleaned,
        measured.cleaned.as_ref(),
        fields,
    )
}

fn shares(
    path: &str,
    rows: &[SourceShare],
    origins: &[ShareOrigins],
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    if rows.len() != origins.len() {
        return Err(missing());
    }
    let path = FieldPath::parse(path)?;
    for (index, (row, origin)) in rows.iter().zip(origins).enumerate() {
        if row.source.kind != origin.kind || row.values != origin.count {
            return Err(missing());
        }
        let mut element = path.clone();
        element.push_index(index)?;
        members(
            &element,
            [
                ("kind", &origin.descriptor),
                ("file", &origin.descriptor),
                ("field", &origin.descriptor),
                ("values", &origin.contribution),
            ],
            fields,
        )?;
    }
    Ok(())
}

fn diagnostics(
    path: &str,
    count: usize,
    origins: &[DiagnosticOrigins],
    read: bool,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    if count != origins.len() {
        return Err(missing());
    }
    let path = FieldPath::parse(path)?;
    for (index, origin) in origins.iter().enumerate() {
        if origin.read.is_some() != read {
            return Err(missing());
        }
        let mut element = path.clone();
        element.push_index(index)?;
        members(
            &element,
            [
                ("part", &origin.part),
                ("attribute", &origin.attribute),
                ("raw", &origin.raw),
            ]
            .into_iter()
            .chain(origin.read.as_ref().map(|operand| ("read", operand))),
            fields,
        )?;
    }
    Ok(())
}

fn cleaned(
    path: &str,
    count: usize,
    evidence: Option<&(usize, FieldOrigin)>,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    match evidence {
        Some((observed, origin)) if *observed == count => {
            fields.insert(FieldPath::parse(path)?, origin.clone())?;
        }
        None if count == 0 => (),
        _ => return Err(missing()),
    }
    Ok(())
}

fn members<'a>(
    path: &FieldPath,
    origins: impl IntoIterator<Item = (&'static str, &'a FieldOrigin)>,
    fields: &mut FieldOrigins,
) -> Result<(), ShipBaseError> {
    for (name, origin) in origins {
        let mut field = path.clone();
        field.push_field(name)?;
        fields.insert(field, origin.clone())?;
    }
    Ok(())
}

fn missing() -> ShipBaseError {
    CatalogError::from(ExportAccountingError::MissingFieldInspection).into()
}
