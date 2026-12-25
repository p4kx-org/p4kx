// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, SourceInventory};

use super::read::Retention;
use super::{
    CatalogRecordSelection, ContractSummaries, ContractSummary, QueryOutput, QueryRequest,
    ShipSpawnPool, SpawnPoolLink, plan,
};
use crate::CatalogError;
use crate::catalog_query_session::ParsedCatalogQueries;

/// Contract summaries with the winning rows' Ship spawn links and referenced pools.
#[derive(Debug)]
#[must_use]
pub struct ContractSummariesWithShipSpawns<'source> {
    summaries: ContractSummaries<'source>,
    encounters: ShipEncounters,
}

#[derive(Debug)]
pub(super) struct ShipEncounters {
    links: Vec<Vec<SpawnPoolLink>>,
    pub(super) pools: Vec<ShipSpawnPool>,
}

impl ShipEncounters {
    pub(super) fn take(query: &mut QueryOutput<'_>) -> Self {
        Self {
            links: std::mem::take(&mut query.projected.ship_links),
            pools: std::mem::take(&mut query.projected.ships),
        }
    }

    pub(super) fn rows<'read, 'source>(
        &'read self,
        rows: &'read [ContractSummary<'source>],
    ) -> impl ExactSizeIterator<Item = (&'read ContractSummary<'source>, &'read [SpawnPoolLink])>
    {
        rows.iter().zip(self.links.iter().map(Vec::as_slice))
    }
}

impl<'source> ContractSummariesWithShipSpawns<'source> {
    fn from_query(mut query: QueryOutput<'source>, inventory: SourceInventory) -> Self {
        Self {
            encounters: ShipEncounters::take(&mut query),
            summaries: ContractSummaries::from_query(query, inventory),
        }
    }

    /// Borrows the summary projection, including its coverage and shared tables.
    #[must_use]
    pub const fn summaries(&self) -> &ContractSummaries<'source> {
        &self.summaries
    }

    /// Pairs every selected row with its ordered Ship links, including empty slices.
    pub fn rows(
        &self,
    ) -> impl ExactSizeIterator<Item = (&ContractSummary<'source>, &[SpawnPoolLink])> {
        self.encounters.rows(&self.summaries.rows)
    }

    /// Borrows the available pools referenced by these rows in canonical GUID order.
    #[must_use]
    pub fn ship_spawns(&self) -> &[ShipSpawnPool] {
        &self.encounters.pools
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies summaries and referenced Ship encounters in one Contract query.
    /// Match links to pools by GUID. A link alone does not establish hostility.
    ///
    /// # Errors
    /// Returns the errors of `with_contract_summaries`.
    pub fn with_contract_summaries_and_ship_spawns<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummariesWithShipSpawns<'_>) -> T,
    ) -> Result<T, CatalogError> {
        let request = QueryRequest {
            selection: plan::Lookup::Owners(selection),
            retention: Retention::SummariesWithShipSpawns,
        };
        request.project(self, cancel, |query, inventory| {
            inspect(ContractSummariesWithShipSpawns::from_query(
                query, inventory,
            ))
        })
    }
}
