// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{
    BoardCandidateSnapshot, ContractEntry, ContractSnapshot, ContractSummaries, ContractSummary,
};
use crate::catalog_queries::LocalContractGeneratorConfiguration;

impl<'source> ContractSnapshot<'source> {
    /// Finds the local configuration for a detailed row in this snapshot, when declared.
    #[must_use]
    pub fn local_generator(
        &self,
        row: &ContractEntry<'_>,
    ) -> Option<&LocalContractGeneratorConfiguration<'source>> {
        details(&self.local_generators, row)
    }
}

impl<'source> ContractSummaries<'source> {
    /// Finds the local configuration for a summary in this snapshot, when declared.
    #[must_use]
    pub fn local_generator(
        &self,
        row: &ContractSummary<'_>,
    ) -> Option<&LocalContractGeneratorConfiguration<'source>> {
        summary(&self.local_generators, row)
    }
}

impl<'source> BoardCandidateSnapshot<'_, 'source> {
    /// Finds the local configuration for a summary in this snapshot, when declared.
    #[must_use]
    pub fn local_generator(
        &self,
        row: &ContractSummary<'_>,
    ) -> Option<&LocalContractGeneratorConfiguration<'source>> {
        summary(self.local_generators, row)
    }
}

pub(super) fn details<'read, 'source>(
    configurations: &'read [LocalContractGeneratorConfiguration<'source>],
    row: &ContractEntry<'_>,
) -> Option<&'read LocalContractGeneratorConfiguration<'source>> {
    let source = &row.base.source;
    find(
        configurations,
        source.record_index(),
        row.base.handler_index,
        source.handler().value_index(),
    )
}

pub(super) fn summary<'read, 'source>(
    configurations: &'read [LocalContractGeneratorConfiguration<'source>],
    row: &ContractSummary<'_>,
) -> Option<&'read LocalContractGeneratorConfiguration<'source>> {
    find(
        configurations,
        row.source_record_index,
        row.handler_index,
        row.source_handler.value_index(),
    )
}

fn find<'read, 'source>(
    configurations: &'read [LocalContractGeneratorConfiguration<'source>],
    record: u32,
    slot: usize,
    occurrence: u64,
) -> Option<&'read LocalContractGeneratorConfiguration<'source>> {
    let index = configurations
        .binary_search_by_key(&(record, slot), |local| {
            (local.record_index(), local.handler_index())
        })
        .ok()?;
    configurations
        .get(index)
        .filter(|local| local.handler().value_index() == occurrence)
}
