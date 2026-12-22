// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::loadout_fields::{self, Scalar};
use crate::catalog_queries::equipment::{CrossSection, RadarProperties};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Radar {
    cross_section_params: Cell<Section>,
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Section {
    Base,
    Actor,
    Manual { cross_section: Cell<Axes> },
    Sdf,
}

#[derive(Serialize)]
struct Axes {
    x: Scalar,
    y: Scalar,
    z: Scalar,
}

impl Radar {
    pub(super) fn cell(
        path: &'static str,
        field: &SourcedValue<RadarProperties>,
    ) -> Result<Cell<Self>, ReducedError> {
        completeness::cell(path, field)?.try_map(|contact| {
            let cross_section_params = completeness::cell(path, &contact.cross_section_params)?
                .try_map(|section| Section::read(path, section))?;
            Ok(Self {
                cross_section_params,
            })
        })
    }
}

impl Section {
    fn read(path: &'static str, section: &CrossSection) -> Result<Self, ReducedError> {
        Ok(match section {
            CrossSection::Base => Self::Base,
            CrossSection::Actor => Self::Actor,
            CrossSection::Sdf => Self::Sdf,
            CrossSection::Manual { cross_section } => Self::Manual {
                cross_section: completeness::cell(path, cross_section)?.try_map(|axes| {
                    Ok::<_, ReducedError>(Axes {
                        x: loadout_fields::scalar(path, axes.x())?,
                        y: loadout_fields::scalar(path, axes.y())?,
                        z: loadout_fields::scalar(path, axes.z())?,
                    })
                })?,
            },
        })
    }
}
