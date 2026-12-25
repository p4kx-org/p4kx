// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::atomic::{AtomicUsize, Ordering};

use p4kx_extraction::{DataForge, DataForgeError, Record};

use super::{ShipBase, ShipBaseOptions};
use crate::entity_selection::{self, Selected};
use crate::guid_text::CatalogGuid;
use crate::{CatalogFailure, CatalogPhase, CatalogProgress, Kind};

/// The ship Records to read, the development leftovers counted and the Records that cannot be
/// checked.
pub(super) struct Selection<'f> {
    pub(super) ships: Vec<Record<'f>>,
    pub(super) skipped: usize,
    pub(super) failures: Vec<CatalogFailure>,
}

impl Selection<'_> {
    pub(super) fn order<Row>(&mut self, rows: &mut [Row], ship: impl Fn(&Row) -> &ShipBase) {
        rows.sort_by_key(|row| CatalogGuid(ship(row).guid).text());
        self.failures
            .sort_by(|a, b| a.record_path.cmp(&b.record_path).then(a.guid.cmp(&b.guid)));
    }
}

impl ShipBaseOptions<'_> {
    pub(crate) fn record_done(&self, done: &AtomicUsize, total: usize) {
        if let Some(progress) = self.progress {
            progress(CatalogProgress {
                phase: CatalogPhase::Records,
                records_done: done.fetch_add(1, Ordering::Relaxed).saturating_add(1),
                records_total: total,
            });
        }
    }
}

enum Check<'source> {
    Ship(Record<'source>),
    Skipped,
}

/// Picks the catalog's vehicle Records that the Filter matches.
pub(super) fn ships<'source>(
    forge: &'source DataForge<'source>,
    options: &ShipBaseOptions<'_>,
) -> Selection<'source> {
    use rayon::iter::{IntoParallelIterator, ParallelIterator};

    let count = u32::try_from(forge.record_count()).unwrap_or(u32::MAX);
    let checked: Vec<_> = (0..count)
        .into_par_iter()
        .filter_map(|index| forge.record(index))
        .filter_map(|record| check(record, options).transpose())
        .collect();
    let mut selection = Selection {
        ships: Vec::new(),
        skipped: 0,
        failures: Vec::new(),
    };
    for result in checked {
        match result {
            Ok(Check::Ship(record)) => selection.ships.push(record),
            Ok(Check::Skipped) => selection.skipped = selection.skipped.saturating_add(1),
            Err(failure) => selection.failures.push(failure),
        }
    }
    selection
}

fn check<'source>(
    record: Record<'source>,
    options: &ShipBaseOptions<'_>,
) -> Result<Option<Check<'source>>, CatalogFailure> {
    let inspect = || -> Result<Option<Check<'source>>, DataForgeError> {
        let path = record.record_path()?;
        if options.filter.is_some_and(|filter| !filter.matches(path)) {
            return Ok(None);
        }
        Ok(
            match entity_selection::select_family_observed(&record, Kind::Ships, |_, _| {})? {
                Some(Selected::Entity(Kind::Ships)) => Some(Check::Ship(record)),
                Some(Selected::Leftover(Kind::Ships)) => Some(Check::Skipped),
                _ => None,
            },
        )
    };
    inspect().map_err(|error| CatalogFailure::of(&record, &error))
}
