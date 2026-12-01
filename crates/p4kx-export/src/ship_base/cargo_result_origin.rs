// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_extraction::{FieldOrigin, Record, SourceUse, SourceUseRole};

use super::super::cargo_container::{CapacityFailure, MeasuredCapacity};
use super::{GeometryOperands, reclassify, value_index};
use crate::build::original_input::OriginalCatalogInput;
use crate::record_header_field::RecordHeaderField;
use crate::{CatalogError, ExportAccountingError};

#[derive(Debug)]
pub(in crate::ship_base) struct CapacityDescriptorOrigins {
    pub(in crate::ship_base) file: FieldOrigin,
    pub(in crate::ship_base) field: FieldOrigin,
}

impl GeometryOperands {
    pub(super) fn descriptor(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        record: &Record<'_>,
        capacity: &MeasuredCapacity<'_>,
        evidence: &[SourceUse],
        validity: &FieldOrigin,
    ) -> Result<Option<CapacityDescriptorOrigins>, CatalogError> {
        let field = match capacity {
            MeasuredCapacity::Open { .. } => {
                let dimensions = name(self.dimensions.as_ref())?;
                reclassify(input, evidence, &[dimensions])?
            }
            MeasuredCapacity::Closed { .. } => {
                let unit = value(self.unit.as_ref())?;
                let amount = name(self.amount.as_ref())?;
                reclassify(input, evidence, &[unit, amount])?
            }
            MeasuredCapacity::Unavailable(_) => return Ok(None),
        };
        let observed = input
            .record_context(record)?
            .observe_header(RecordHeaderField::FileName, SourceUseRole::Conversion)?;
        let uses = &input.origins().uses;
        let path = uses.origin(&[observed], true);
        let file = uses.origin_with_origins([validity, &path], true)?;
        Ok(Some(CapacityDescriptorOrigins { file, field }))
    }

    pub(super) fn issue(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        capacity: &MeasuredCapacity<'_>,
        evidence: &[SourceUse],
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let issue = match capacity {
            MeasuredCapacity::Unavailable(CapacityFailure::UnknownInventoryType(_)) => {
                let kind = value(self.kind.as_ref())?;
                reclassify(input, evidence, &[kind])?
            }
            MeasuredCapacity::Unavailable(CapacityFailure::InvalidDimensions(_)) => {
                let [x, y, z] = self.axes.each_ref().map(|axis| value(axis.as_ref()));
                reclassify(input, evidence, &[x?, y?, z?])?
            }
            MeasuredCapacity::Unavailable(CapacityFailure::MissingAmount(_)) => {
                let unit = value(self.unit.as_ref())?;
                reclassify(input, evidence, &[unit])?
            }
            MeasuredCapacity::Unavailable(CapacityFailure::InvalidAmount { .. }) => {
                let unit = value(self.unit.as_ref())?;
                let amount = value(self.amount.as_ref())?;
                reclassify(input, evidence, &[unit, amount])?
            }
            _ => return Ok(None),
        };
        Ok(Some(issue))
    }
}

fn name(range: Option<&Range<usize>>) -> Result<usize, CatalogError> {
    let range = range.ok_or(ExportAccountingError::UnobservedFailure)?;
    if range.len() != 2 {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    Ok(range.start)
}

fn value(range: Option<&Range<usize>>) -> Result<usize, CatalogError> {
    value_index(range.ok_or(ExportAccountingError::UnobservedFailure)?)
}
