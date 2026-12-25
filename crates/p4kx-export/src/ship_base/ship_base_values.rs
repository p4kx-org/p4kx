// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use p4kx_assembly::{ArchiveFiles, Entities};
use p4kx_extraction::{Build, CancelToken, DataForgeEntry, EvidenceStatus, Record};

use super::{ShipBase, ShipBaseOptions, select};
use crate::catalog_queries::{ArchiveValuesOnly, CatalogLanguageSelection, CatalogQuerySession};
use crate::catalog_query_session;
use crate::ship_pool::ShipPool;
use crate::{CatalogError, CatalogFailure};

/// Standalone ship measurements and selection diagnostics without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShipBaseValues {
    /// Build of the open Archive, if available.
    pub build: Option<Build>,
    /// Ships in canonical GUID text order, with physical order breaking ties.
    pub rows: Vec<ShipBaseValue>,
    /// Records that could not be selected or read, ordered by path and GUID.
    pub failures: Vec<CatalogFailure>,
    /// Matching development leftovers excluded from the result.
    pub skipped: usize,
    /// Values cannot certify complete dependencies or unencrypted inputs.
    pub evidence: EvidenceStatus,
}

/// Full base data of a single physical Ship Record.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShipBaseValue {
    /// Physical Record index within this DataForge, independent of GUID aliases.
    pub record_index: u32,
    /// Measured values including technical file and field labels.
    pub base: ShipBase,
    /// Source and dependency checks skipped for this Ship.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Reads ship base values with the filter, cancellation and progress of `options`.
    /// Export timestamps and public patches are ignored.
    ///
    /// # Errors
    /// Returns an error for an unreadable DataForge, Archive change or cancellation.
    pub fn read_ship_base(
        &self,
        options: &ShipBaseOptions<'_>,
    ) -> Result<ShipBaseValues, CatalogError> {
        let session = CatalogQuerySession::open(
            self.archive,
            CatalogLanguageSelection::Selected(&[]),
            options.cancel,
        )?;
        read(&session, options)
    }

    /// Reads the same values as [`Self::read_ship_base`] from an already decoded Entry.
    ///
    /// # Errors
    /// Returns an error for an unreadable or foreign Entry, Archive change or cancellation.
    pub fn read_ship_base_from(
        &self,
        entry: &DataForgeEntry,
        options: &ShipBaseOptions<'_>,
    ) -> Result<ShipBaseValues, CatalogError> {
        let session = CatalogQuerySession::from_entry(
            self.archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            options.cancel,
        )?;
        read(&session, options)
    }
}

fn read(
    session: &CatalogQuerySession<'_>,
    options: &ShipBaseOptions<'_>,
) -> Result<ShipBaseValues, CatalogError> {
    let parsed = session.parsed(options.cancel)?;
    parsed.project(options.cancel, |archive, _, forge| {
        let mut selection = select::ships(forge, options);
        catalog_query_session::checkpoint(options.cancel)?;
        let mut rows = if selection.ships.is_empty() {
            Vec::new()
        } else {
            let files = ArchiveFiles::new(archive);
            let stop = || options.cancel.is_some_and(CancelToken::is_cancelled);
            let mut pool = ShipPool::for_sdk_fleet(Arc::new(Entities::new(forge)), &files);
            if options.cancel.is_some() {
                pool = pool.with_plain_stop(&stop);
            }
            read_selected(&pool, &selection.ships, options, &mut selection.failures)?
        };
        selection.order(&mut rows, |row| &row.base);
        Ok(ShipBaseValues {
            build: archive.build().cloned(),
            rows,
            failures: selection.failures,
            skipped: selection.skipped,
            evidence: EvidenceStatus::Unassessed,
        })
    })
}

fn read_selected<'source>(
    pool: &ShipPool<'source>,
    records: &[Record<'source>],
    options: &ShipBaseOptions<'_>,
    failures: &mut Vec<CatalogFailure>,
) -> Result<Vec<ShipBaseValue>, CatalogError> {
    use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

    let done = AtomicUsize::new(0);
    let mut rows = Vec::with_capacity(records.len());
    for batch in records.chunks(rayon::current_num_threads()) {
        let reads: Vec<_> = batch
            .par_iter()
            .map(|record| {
                catalog_query_session::checkpoint(options.cancel)?;
                let result = pool.read_base(record).map(|base| ShipBaseValue {
                    record_index: record.index(),
                    base,
                    evidence: EvidenceStatus::Unassessed,
                });
                catalog_query_session::checkpoint(options.cancel)?;
                options.record_done(&done, records.len());
                Ok::<_, CatalogError>(result)
            })
            .collect();
        for read in reads {
            match read? {
                Ok(row) => rows.push(row),
                Err(failure) => failures.push(failure),
            }
        }
    }
    Ok(rows)
}

#[cfg(test)]
#[path = "ship_base_values_tests.rs"]
mod tests;
