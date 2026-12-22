// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;

use super::ReducedError;
use super::cargo_measurements::Dimensions;
use super::cell::Cell;
use super::completeness;
use super::number::Number;
use crate::catalog_queries::equipment::InventoryVector3;
use crate::resource_float::ResourceFloat32;

pub(super) type Scalar = Cell<Number<'static>>;

pub(super) fn scalar(
    path: &'static str,
    field: &SourcedValue<ResourceFloat32>,
) -> Result<Scalar, ReducedError> {
    Ok(completeness::cell(path, field)?.map(Number::from))
}

pub(super) fn vector(
    path: &'static str,
    field: &SourcedValue<InventoryVector3<'_>>,
) -> Result<Cell<Dimensions>, ReducedError> {
    completeness::cell(path, field)?.try_map(|axes| {
        for axis in [axes.x(), axes.y(), axes.z()] {
            completeness::value(path, axis)?;
        }
        Ok(Dimensions::from(axes))
    })
}
