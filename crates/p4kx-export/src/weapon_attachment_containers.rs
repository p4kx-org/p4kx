// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Exact declaration matches and container cardinality for a mounted Record.

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::UnplacedReason;
use crate::CatalogError;
use crate::ExportAccountingError;
use crate::catalog_v3::catalog_ammo_bindings::AmmoBinding;
use crate::catalog_v3::catalog_ammo_bindings::ContainerAmmoSlots;
use crate::catalog_v3::catalog_ammo_bindings::WeaponMagazineSlots;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum DeclaredContainer {
    Primary,
    Secondary {
        #[schemars(range(max = "u32::MAX"))]
        slot_index: u32,
    },
    None,
}

impl DeclaredContainer {
    pub(super) fn for_record(
        slots: &WeaponMagazineSlots<'_>,
        record: u32,
    ) -> Result<Self, CatalogError> {
        if slots
            .primary_magazine()
            .value()
            .and_then(|link| link.resolved_index())
            == Some(record)
        {
            return Ok(Self::Primary);
        }
        let position = slots.secondary_magazines().value().and_then(|entries| {
            entries.iter().position(|entry| {
                entry
                    .value()
                    .and_then(|slot| slot.magazine().value())
                    .and_then(|link| link.resolved_index())
                    == Some(record)
            })
        });
        match position {
            Some(index) => Ok(Self::Secondary {
                slot_index: u32::try_from(index)
                    .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?,
            }),
            None => Ok(Self::None),
        }
    }
}

pub(crate) enum Container<Index> {
    Absent,
    Unplaced(UnplacedReason),
    Unique(Index),
}

impl<Index> Container<Index> {
    pub(crate) fn from_bindings<E>(
        bindings: &[AmmoBinding<'_>],
        resolve: impl FnOnce(&ContainerAmmoSlots<'_>) -> Result<Self, E>,
    ) -> Result<Self, E> {
        let mut slots = bindings.iter().filter_map(|binding| match binding {
            AmmoBinding::ContainerSlots { value } => Some(value),
            AmmoBinding::WeaponMagazineSlots { .. } => None,
        });
        match (slots.next(), slots.next()) {
            (None, _) => Ok(Self::Absent),
            (Some(slot), None) => resolve(slot),
            (Some(_), Some(_)) => Ok(Self::Unplaced(UnplacedReason::AmbiguousContainer)),
        }
    }

    pub(crate) fn index(self) -> Option<Index> {
        match self {
            Self::Unique(index) => Some(index),
            Self::Absent | Self::Unplaced(_) => None,
        }
    }
}

impl Container<SourcedValue<u32>> {
    pub(crate) fn from_slots(slots: &ContainerAmmoSlots<'_>) -> Self {
        let link = slots
            .primary_ammo()
            .value()
            .filter(|link| link.resolved_index().is_some());
        link.map_or(Self::Unplaced(UnplacedReason::UnresolvedAmmo), |link| {
            Self::Unique(link.target_record_index().clone())
        })
    }
}
