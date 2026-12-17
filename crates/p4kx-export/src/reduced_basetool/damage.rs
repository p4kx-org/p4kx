// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::number::Number;
use crate::catalog_v3::ammo_definition::{AuthoredDamage, DamageChannels};

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum Damage {
    Base,
    Info {
        value: Box<DamageChannels<Cell<Number<'static>>>>,
    },
    Parameters,
}

impl Damage {
    pub(super) fn cell(
        path: &'static str,
        source: &SourcedValue<AuthoredDamage<'_>>,
    ) -> Result<Cell<Self>, ReducedError> {
        completeness::cell(path, source)?.try_map(|original| {
            Ok(match original {
                AuthoredDamage::Base => Self::Base,
                AuthoredDamage::Info { value } => Self::Info {
                    value: Box::new(value.channels().try_map(|channel| {
                        completeness::cell(path, channel).map(|cell| cell.map(Number::from))
                    })?),
                },
                AuthoredDamage::Parameters { .. } => Self::Parameters,
            })
        })
    }
}
