// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourceValueState};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use crate::catalog_queries::equipment::resource_topology::{
    PowerPool, PowerPoolField, PowerPoolSetup, ResourceNetworkLinks,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogTable;

pub(super) const PATH: &str = "declarations.resourceNetworkLinks";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_resource_network_links(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_selected(PATH, &snapshot, scratch, cancel, Links::read)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Links<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    resource_network_power_pools: Cell<Setup<'read>>,
}

impl<'read> Links<'read> {
    fn read(original: &'read ResourceNetworkLinks<'_>) -> Result<Self, ReducedError> {
        ComponentKey::read(original.owner(), PATH)?;
        let pools = completeness::cell(PATH, original.resource_network_power_pools())?;
        Ok(Self {
            owner: original.owner().into(),
            resource_network_power_pools: pools.try_map(|_| {
                Setup::read(
                    original
                        .power_pools()
                        .ok_or(ReducedError::IncompleteScope(PATH))?,
                )
            })?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Setup<'read> {
    max_default_distribution: Cell<bool>,
    item_pools: Cell<Vec<Cell<Allocation<'read>>>>,
}

impl<'read> Setup<'read> {
    fn read(original: PowerPoolSetup<'read, '_>) -> Result<Self, ReducedError> {
        Ok(Self {
            max_default_distribution: field(original.max_default_distribution())?,
            item_pools: field(original.item_pools())?.try_map(|items| {
                items
                    .slots()
                    .map(|(_, slot)| field(slot)?.try_map(Allocation::read))
                    .collect::<Result<_, ReducedError>>()
            })?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Allocation<'read> {
    source_type: Cell<&'read str>,
    item_type: Cell<&'read str>,
    pool_size: Cell<i32>,
    max_item_count: Cell<i32>,
}

impl<'read> Allocation<'read> {
    fn read(original: PowerPool<'read, '_>) -> Result<Self, ReducedError> {
        Ok(Self {
            source_type: completeness::cell(PATH, original.source_type())?.map(|name| *name),
            item_type: field(original.item_type())?,
            pool_size: field(original.pool_size())?,
            max_item_count: field(original.max_item_count())?,
        })
    }
}

fn field<T>(source: PowerPoolField<'_, '_, T>) -> Result<Cell<T>, ReducedError> {
    let (node, value) = match source {
        PowerPoolField::Present { node, value } => (node, Some(value)),
        PowerPoolField::Unavailable(node) => (node, None),
        PowerPoolField::Missing => {
            return Ok(Cell {
                state: SourceValueState::Absent,
                value: None,
                contains_encrypted_source: None,
            });
        }
        PowerPoolField::Ambiguous | PowerPoolField::MissingNode | PowerPoolField::Unexpected(_) => {
            return Err(ReducedError::IncompleteScope(PATH));
        }
    };
    let cell = completeness::cell(PATH, node.value())?;
    Ok(Cell {
        state: cell.state,
        value,
        contains_encrypted_source: cell.contains_encrypted_source,
    })
}
