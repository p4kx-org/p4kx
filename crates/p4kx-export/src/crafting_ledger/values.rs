// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, EvidenceStatus, Filter, Record, TreeBuilder};

use crate::catalog_query_session;
use crate::{CatalogError, CatalogFailure, Crafting};

use super::fault::Fault;
use super::projection::{self, Evidence, Piece, ProjectError};
use super::{ReadCrafting, ReadMode, assemble, read, selection};

/// Interpreted crafting data without source or dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct CraftingValues<'source> {
    /// Selected crafting data including read failures and warnings.
    pub data: Crafting<'source>,
    /// Explicit status of the skipped assessment.
    pub evidence: EvidenceStatus,
}

/// Reads the same crafting values as [`crate::read_crafting`] without optional source evidence.
/// The result cannot establish complete dependencies or unencrypted inputs.
///
/// # Errors
///
/// Returns [`CatalogError::Cancelled`] when the request is cancelled.
pub fn read_crafting_values_only<'source>(
    forge: &'source DataForge<'_>,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
) -> Result<CraftingValues<'source>, CatalogError> {
    catalog_query_session::checkpoint(cancel)?;
    let records: Vec<_> = forge.records().collect();
    let result = read_values(&records, filter, cancel)?;
    catalog_query_session::checkpoint(cancel)?;
    Ok(CraftingValues {
        data: result.data,
        evidence: EvidenceStatus::Unassessed,
    })
}

fn read_values<'source>(
    records: &[Record<'source>],
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
) -> Result<ReadCrafting<'source>, CatalogError> {
    let pieces = read::collect(records, cancel, |trees, record| {
        value(trees, record, filter, cancel)
    })?;
    let result = assemble::values(pieces);
    read::finish(result, records, cancel, None, ReadMode::Interpreted)
}

fn value<'source>(
    trees: &mut TreeBuilder<'source>,
    record: &Record<'source>,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
) -> Result<Option<Piece<'source>>, CatalogError> {
    let failed = |fault: Fault<'_>| {
        fault
            .compatibility_failure(record, filter)
            .then(|| Piece::ValueFailure(CatalogFailure::of(record, fault.error())))
    };
    let selected = match selection::choose(record, filter) {
        Ok(Some(selected)) => selected,
        Ok(None) => return Ok(None),
        Err(error) => return Ok(failed(Fault::Read(&error))),
    };
    let tree = match selected.build(trees, record) {
        Ok(Some(tree)) => tree,
        Ok(None) => return Ok(Some(Piece::Skipped)),
        Err(error) => return Ok(failed(Fault::Read(&error))),
    };
    catalog_query_session::checkpoint(cancel)?;
    match projection::project(selected.action, &tree, cancel, Evidence::ValuesOnly) {
        Ok(piece) => Ok(piece),
        Err(ProjectError::Catalog(error)) => Err(error),
        Err(ProjectError::Source(error)) => Ok(failed(Fault::Projection(&error))),
    }
}

#[cfg(test)]
#[path = "values_tests.rs"]
mod tests;
