// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, SourcedValue};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_queries::ship_source_values::ShipSourceValue;
use crate::catalog_query_session::checkpoint;
use crate::ship::ShipSource;
use crate::variant_decision::VariantDecision;
use crate::variant_use_sets::VariantSourceUseSets;
use crate::{CatalogError, ExportAccountingError, ship_variant_survey};

pub(super) fn project<'source>(
    archive: &'source Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    rows: &mut [ShipSource<'source>],
    coverage: &mut CatalogRecordCoverage,
    cancel: Option<&CancelToken>,
) -> Result<VariantSourceUseSets, CatalogError> {
    let requests = rows.iter().map(|row| {
        Ok((
            index(row.source().record_index())?,
            row.vehicle_definition(),
        ))
    });
    let mut result = ship_variant_survey::read(archive, input, requests, cancel)?;
    for row in rows.iter_mut() {
        checkpoint(cancel)?;
        let physical = index(row.source().record_index())?;
        let decision = result
            .decisions
            .remove(&physical)
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        if !decision.origin().source_set_complete() {
            coverage.incomplete_fields.push(physical);
        }
        row.set_variant(decision);
    }
    coverage.incomplete_fields.sort_unstable();
    coverage.incomplete_fields.dedup();
    VariantSourceUseSets::from_decisions(rows.iter().map(ShipSource::variant_decision))
}

pub(super) fn project_values(
    archive: &Archive,
    input: &OriginalCatalogInput<'_, '_>,
    rows: &mut [ShipSourceValue<'_>],
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    let requests = rows
        .iter()
        .filter(|row| row.definition_prefix_complete)
        .map(|row| Ok((index(row.source.record_index())?, &row.vehicle_definition)));
    let mut result = ship_variant_survey::read(archive, input, requests, cancel)?;
    for row in rows {
        checkpoint(cancel)?;
        let physical = index(row.source.record_index())?;
        let decision = if row.definition_prefix_complete {
            result
                .decisions
                .remove(&physical)
                .ok_or(ExportAccountingError::MissingFieldInspection)?
        } else {
            VariantDecision::unresolved(&input.origins().uses)
        };
        row.variant = Some(decision);
    }
    Ok(())
}

fn index(field: &SourcedValue<u32>) -> Result<u32, CatalogError> {
    field
        .value()
        .copied()
        .ok_or_else(|| ExportAccountingError::MissingFieldInspection.into())
}
