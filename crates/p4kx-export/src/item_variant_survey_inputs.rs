// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForgeError, Record, SourceLocation, SourceUseRole};

use crate::build::original_input::{self, OriginalCatalogInput};
use crate::entity_selection::{self, Selected};
use crate::item_variant::Comparison;
use crate::record_header_field::{RecordHeaderField, RecordHeaderInput};
use crate::variant_evidence::VariantEvidence;
use crate::{CatalogError, ExportAccountingError};

pub(super) struct Admission {
    pub(super) selection: Result<Option<Selected>, DataForgeError>,
    pub(super) uses: Vec<(RecordHeaderInput, SourceUseRole)>,
}

pub(super) fn admission(input: &OriginalCatalogInput<'_, '_>, record: &Record<'_>) -> Admission {
    let mut uses = Vec::new();
    let selection = entity_selection::select_item_observed(record, |field, role| {
        if input.collects_evidence() || role == SourceUseRole::Attempted {
            uses.push((field, role));
        }
    });
    #[cfg(test)]
    crate::variants::observation::header(uses.len());
    Admission { selection, uses }
}

pub(super) fn observe_header(
    input: &OriginalCatalogInput<'_, '_>,
    record: &Record<'_>,
    admission: Vec<(RecordHeaderInput, SourceUseRole)>,
    complete: bool,
) -> Result<Comparison, CatalogError> {
    let context = input.record_context(record)?;
    let mut observed = Vec::new();
    for (field, role) in admission {
        context.append_header_input(field, role, &mut observed)?;
    }
    if !input.collects_evidence() {
        return Ok(Comparison::from_readable(complete));
    }
    for field in [RecordHeaderField::Guid, RecordHeaderField::RecordIndex] {
        observed.push(context.observe_header(field, SourceUseRole::Selector)?);
    }
    Ok(Comparison::Checked(VariantEvidence::from_uses(
        &input.origins().uses,
        &observed,
        complete,
    )))
}

pub(super) fn failed_body(
    input: &OriginalCatalogInput<'_, '_>,
    record: &Record<'_>,
    admission: Vec<(RecordHeaderInput, SourceUseRole)>,
) -> Result<Comparison, CatalogError> {
    let body = input.origins().dataforge.at(
        original_input::record_body_location(record.index()),
        SourceUseRole::Attempted,
    )?;
    let header = observe_header(input, record, admission, false)?;
    if !input.collects_evidence() {
        return Ok(Comparison::Unreadable);
    }
    let uses = &input.origins().uses;
    let body = VariantEvidence::from_uses(uses, &[body], false);
    VariantEvidence::join(uses, [header.checked()?, &body], false).map(Comparison::Checked)
}

pub(super) fn component_census(
    input: &OriginalCatalogInput<'_, '_>,
    inspected_headers: usize,
) -> Result<Comparison, CatalogError> {
    if inspected_headers != input.forge().record_count() {
        return Err(ExportAccountingError::MissingFieldInspection.into());
    }
    if !input.collects_evidence() {
        return Ok(Comparison::Readable);
    }
    let uses = &input.origins().uses;
    let end =
        u64::try_from(inspected_headers).map_err(|_| ExportAccountingError::CounterOverflow)?;
    let components = input.origins().dataforge.at(
        SourceLocation::Subresource {
            namespace: "dataforgeItemComponentSurvey".to_owned(),
            indices: vec![0, end],
            field: "Components".to_owned(),
        },
        SourceUseRole::Selector,
    )?;
    let components = uses.origin(&[components], true);
    let headers = original_input::record_inventory(input)?;
    let origin = uses.origin_with_origins([&headers, &components], true)?;
    Ok(Comparison::Checked(VariantEvidence::from_origin(origin)))
}
