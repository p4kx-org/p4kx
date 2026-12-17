// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::number::Number;
use crate::catalog_queries::equipment::fuel::ResourceCapacity;
use crate::catalog_v3::inventory_dimensions::InventoryVector3;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Capacity<'read> {
    source_type: Cell<&'read str>,
    #[serde(flatten)]
    amount: Amount<'read>,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Amount<'read> {
    Base,
    CentiCargoUnit {
        #[serde(rename = "centiSCU")]
        centi_scu: Cell<&'read i32>,
    },
    MicroCargoUnit {
        #[serde(rename = "microSCU")]
        micro_scu: Cell<&'read i32>,
    },
    StandardCargoUnit {
        standard_cargo_units: Cell<Number<'static>>,
    },
    UnknownUnit,
}

impl<'read> Capacity<'read> {
    pub(super) fn cell(
        path: &'static str,
        source: &'read SourcedValue<ResourceCapacity<'_>>,
    ) -> Result<Cell<Self>, ReducedError> {
        completeness::cell(path, source)?.try_map(|value| Self::read(path, value))
    }

    fn read(
        path: &'static str,
        original: &'read ResourceCapacity<'_>,
    ) -> Result<Self, ReducedError> {
        let amount = match original {
            ResourceCapacity::Base { .. } => Amount::Base,
            ResourceCapacity::CentiCargoUnit { centi_scu, .. } => Amount::CentiCargoUnit {
                centi_scu: completeness::cell(path, centi_scu)?,
            },
            ResourceCapacity::MicroCargoUnit { micro_scu, .. } => Amount::MicroCargoUnit {
                micro_scu: completeness::cell(path, micro_scu)?,
            },
            ResourceCapacity::StandardCargoUnit {
                standard_cargo_units,
                ..
            } => Amount::StandardCargoUnit {
                standard_cargo_units: completeness::cell(path, standard_cargo_units)?
                    .map(Number::from),
            },
            ResourceCapacity::UnknownUnit { .. } => Amount::UnknownUnit,
        };
        Ok(Self {
            source_type: completeness::cell(path, original.source().source_type())?
                .map(|name| *name),
            amount,
        })
    }
}

#[derive(Serialize)]
pub(super) struct Dimensions {
    x: Cell<Number<'static>>,
    y: Cell<Number<'static>>,
    z: Cell<Number<'static>>,
}

impl From<&InventoryVector3<'_>> for Dimensions {
    fn from(vector: &InventoryVector3<'_>) -> Self {
        Self {
            x: Cell::from(vector.x()).map(Number::from),
            y: Cell::from(vector.y()).map(Number::from),
            z: Cell::from(vector.z()).map(Number::from),
        }
    }
}
