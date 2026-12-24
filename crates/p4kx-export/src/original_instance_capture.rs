// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Location, Reference, ReferenceOrigin, SourceEvidenceError, SourceLocation, SourceUse,
    SourceUseRole, SourceValue, Step,
};

use super::{OriginalDatum, OriginalInstanceLocation, OriginalTargetShape, OriginalValueFact};
use crate::{CatalogError, ExportAccountingError};

pub(super) fn read<'source>(
    site: &OriginalValueFact<'_, '_, 'source>,
    reference: &Reference<'source>,
    admitted: ReferenceOrigin<'_, 'source>,
    location: &Location<'source>,
    selector: Option<&SourceUse>,
) -> Result<OriginalTargetShape<'source>, CatalogError> {
    if admitted.record_index() != site.scope().record().index() {
        return Err(SourceEvidenceError::ForeignEvidence.into());
    }
    let positions = admitted
        .instance_positions()
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    if positions.len() != location.steps().len() || positions.is_empty() {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let inputs = if let Some(selector) = selector {
        let at = tuple(
            admitted.record_index(),
            positions,
            format!("{}.$type", location.as_str()),
        );
        let input = site.scope().dataforge().at(at, SourceUseRole::Selector)?;
        vec![input, selector.clone()]
    } else {
        Vec::new()
    };
    let source_type = OriginalDatum::observed(
        SourceValue::Present(reference.type_name()),
        inputs,
        selector.is_some(),
    );
    let retained = admitted
        .shared_instance_location()
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    if !std::ptr::eq(retained.as_ref(), location) {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let location = location_fact(site, admitted.record_index(), positions, location, selector)?
        .map(|_| OriginalInstanceLocation::new(retained))?;
    Ok(OriginalTargetShape::Instance {
        source_type,
        location,
    })
}

fn location_fact(
    site: &OriginalValueFact<'_, '_, '_>,
    record_index: u32,
    positions: &[u64],
    location: &Location<'_>,
    selector: Option<&SourceUse>,
) -> Result<OriginalDatum<String>, CatalogError> {
    let mut field = String::new();
    let mut inputs: Vec<_> = selector.into_iter().cloned().collect();
    for (index, step) in location.steps().iter().enumerate() {
        append_step(&mut field, *step, positions.get(index).copied())?;
        if selector.is_some() {
            let prefix = positions
                .get(..=index)
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            let part = match step {
                Step::Field(_) => format!("{field}.$fieldName"),
                Step::Element(_) => field.clone(),
            };
            inputs.push(
                site.scope()
                    .dataforge()
                    .at(tuple(record_index, prefix, part), SourceUseRole::Conversion)?,
            );
        }
    }
    if field != location.as_str() {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    Ok(OriginalDatum::observed(
        SourceValue::Present(field),
        inputs,
        selector.is_some(),
    ))
}

fn append_step(
    field: &mut String,
    step: Step<'_>,
    position: Option<u64>,
) -> Result<(), ExportAccountingError> {
    use std::fmt::Write as _;

    match step {
        Step::Field(name) => {
            if !field.is_empty() {
                field.push('.');
            }
            field.push_str(name);
        }
        Step::Element(ordinal) => {
            if position != Some(u64::from(ordinal)) {
                return Err(ExportAccountingError::ConflictingSourceDatum);
            }
            write!(field, "[{ordinal}]").map_err(ExportAccountingError::FieldPath)?;
        }
    }
    Ok(())
}

fn tuple(record_index: u32, positions: &[u64], field: String) -> SourceLocation {
    let mut indices = Vec::with_capacity(positions.len() + 1);
    indices.push(u64::from(record_index));
    indices.extend_from_slice(positions);
    SourceLocation::Subresource {
        namespace: "dataforgeTraversal".to_owned(),
        indices,
        field,
    }
}
