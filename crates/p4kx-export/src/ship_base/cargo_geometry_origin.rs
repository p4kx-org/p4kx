// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_extraction::{FieldOrigin, Record, SourceUse, SourceUseRef, SourceUseRole};

use super::cargo_container::{CapacityFailure, DimensionAxis, MeasuredCapacity, OperandRole};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original;
use crate::{CatalogError, ExportAccountingError};

#[path = "cargo_result_origin.rs"]
mod result;
use result::CapacityDescriptorOrigins;

#[derive(Debug)]
pub(in crate::ship_base) struct GeometryOrigin {
    pub(in crate::ship_base) shape: FieldOrigin,
    pub(in crate::ship_base) capacity_validity: FieldOrigin,
    pub(in crate::ship_base) dimensions: DimensionsOrigin,
    pub(in crate::ship_base) descriptor: Option<CapacityDescriptorOrigins>,
    pub(in crate::ship_base) issue: Option<FieldOrigin>,
    pub(super) read_attempts: Vec<SourceUseRef>,
}

#[derive(Debug)]
pub(in crate::ship_base) enum DimensionsOrigin {
    Open {
        axes: [FieldOrigin; 3],
        cells: FieldOrigin,
    },
    Unavailable {
        origin: FieldOrigin,
        uses_capacity_attempts: bool,
    },
}

#[derive(Default)]
pub(super) struct GeometryOperands {
    kind: Option<Range<usize>>,
    dimensions: Option<Range<usize>>,
    unit: Option<Range<usize>>,
    amount: Option<Range<usize>>,
    axes: [Option<Range<usize>>; 3],
}

impl GeometryOperands {
    pub(super) const fn record(&mut self, role: OperandRole, range: Range<usize>) {
        match role {
            OperandRole::InventoryKind => self.kind = Some(range),
            OperandRole::Field => self.dimensions = Some(range),
            OperandRole::Kind => self.unit = Some(range),
            OperandRole::Amount => self.amount = Some(range),
            OperandRole::Dimension(axis) => {
                let [x, y, z] = &mut self.axes;
                let operand = match axis {
                    DimensionAxis::X => x,
                    DimensionAxis::Y => y,
                    DimensionAxis::Z => z,
                };
                *operand = Some(range);
            }
        }
    }

    pub(super) fn finish(
        self,
        input: &OriginalCatalogInput<'_, '_>,
        record: &Record<'_>,
        capacity: &MeasuredCapacity<'_>,
        evidence: &[SourceUse],
    ) -> Result<GeometryOrigin, CatalogError> {
        let kind = self
            .kind
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let shape_input = match capacity {
            MeasuredCapacity::Open { .. } | MeasuredCapacity::Closed { .. } => {
                Some(value_index(kind)?)
            }
            MeasuredCapacity::Unavailable(_) => None,
        };
        let capacity_validity = reclassify(input, evidence, &[])?;
        let shape = if let Some(operand) = shape_input {
            reclassify(input, evidence, &[operand])?
        } else {
            capacity_validity.clone()
        };
        let dimensions = self.dimensions(input, capacity, evidence, kind, &capacity_validity)?;
        let descriptor = self.descriptor(input, record, capacity, evidence, &capacity_validity)?;
        let issue = self.issue(input, capacity, evidence)?;
        Ok(GeometryOrigin {
            shape,
            capacity_validity,
            dimensions,
            descriptor,
            issue,
            read_attempts: original::attempted_source_refs(&input.origins().uses, evidence),
        })
    }

    fn dimensions(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        capacity: &MeasuredCapacity<'_>,
        evidence: &[SourceUse],
        kind: &Range<usize>,
        capacity_validity: &FieldOrigin,
    ) -> Result<DimensionsOrigin, CatalogError> {
        let dimensions = match capacity {
            MeasuredCapacity::Open { .. } => {
                let [x, y, z] = self.axes.each_ref().map(|operand| {
                    let range = operand
                        .as_ref()
                        .ok_or(ExportAccountingError::UnobservedFailure)?;
                    reclassify(input, evidence, &[value_index(range)?])
                });
                DimensionsOrigin::Open {
                    axes: [x?, y?, z?],
                    cells: input.origins().uses.origin(evidence, complete(evidence)),
                }
            }
            MeasuredCapacity::Closed { .. }
            | MeasuredCapacity::Unavailable(
                CapacityFailure::MissingCargoUnit
                | CapacityFailure::MissingAmount(_)
                | CapacityFailure::InvalidAmount { .. },
            ) => {
                let kind_evidence = evidence
                    .get(..kind.end)
                    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
                DimensionsOrigin::Unavailable {
                    origin: reclassify(input, kind_evidence, &[])?,
                    uses_capacity_attempts: false,
                }
            }
            MeasuredCapacity::Unavailable(_) => DimensionsOrigin::Unavailable {
                origin: capacity_validity.clone(),
                uses_capacity_attempts: true,
            },
        };
        Ok(dimensions)
    }
}

fn value_index(range: &Range<usize>) -> Result<usize, CatalogError> {
    // Each present operand has a field-name selector followed by its physical value.
    if range.len() != 2 {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    Ok(range.end - 1)
}

fn reclassify(
    input: &OriginalCatalogInput<'_, '_>,
    evidence: &[SourceUse],
    converted: &[usize],
) -> Result<FieldOrigin, CatalogError> {
    let scope = &input.origins().dataforge;
    let mut operands = Vec::with_capacity(evidence.len());
    for (index, used) in evidence.iter().enumerate() {
        let role = if converted.contains(&index) {
            SourceUseRole::Conversion
        } else if used.role() == SourceUseRole::Conversion {
            SourceUseRole::Selector
        } else {
            used.role()
        };
        operands.push(if role == used.role() {
            used.clone()
        } else {
            scope.at_observed_location(used, role)?
        });
    }
    Ok(input.origins().uses.origin(&operands, complete(evidence)))
}

fn complete(evidence: &[SourceUse]) -> bool {
    evidence
        .iter()
        .all(|used| used.role() != SourceUseRole::Attempted)
}
