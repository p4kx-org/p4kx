// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::atomic::{AtomicUsize, Ordering};

use super::LoadoutRecordCache;

/// Record cache activity between two whole-window samples.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct LoadoutReadCounts {
    /// Reads served directly by retained trees, including seeded trees.
    pub hits: usize,
    /// Successful tree constructions, including concurrent duplicates.
    pub built: usize,
    /// Constructions for Records already built since profiling started.
    pub rebuilt: usize,
    /// Rebuilds within this window for a Record eligible for retention.
    pub local_rebuilds: usize,
    /// Successful builds whose tree was already inserted by another reader.
    pub concurrent: usize,
    /// Successful builds excluded from reuse by incomplete values or size.
    pub excluded: usize,
}

pub(super) struct ReadProfile {
    seen: Box<[AtomicUsize]>,
    window: AtomicUsize,
    local_rebuilds: AtomicUsize,
    concurrent: AtomicUsize,
    excluded: AtomicUsize,
    hits: AtomicUsize,
    built: AtomicUsize,
    rebuilt: AtomicUsize,
}

impl ReadProfile {
    pub(super) fn hit(&self) {
        self.hits.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn built(&self, index: u32, retained: bool) {
        self.built.fetch_add(1, Ordering::Relaxed);
        if !retained {
            self.excluded.fetch_add(1, Ordering::Relaxed);
        }
        let window = self.window.load(Ordering::Relaxed);
        if let Ok(index) = usize::try_from(index)
            && let Some(seen) = self.seen.get(index)
        {
            let previous = seen.swap(window, Ordering::Relaxed);
            if previous != 0 {
                self.rebuilt.fetch_add(1, Ordering::Relaxed);
            }
            if previous == window && retained {
                self.local_rebuilds.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    pub(super) fn concurrent(&self) {
        self.concurrent.fetch_add(1, Ordering::Relaxed);
    }
}

impl LoadoutRecordCache<'_> {
    /// Starts profiling on first use and drains the counters between completed windows.
    #[must_use]
    pub fn take_read_counts(&self) -> LoadoutReadCounts {
        let profile = self.profile.get_or_init(|| ReadProfile {
            seen: (0..self.forge.record_count())
                .map(|_| AtomicUsize::new(0))
                .collect(),
            window: AtomicUsize::new(0),
            local_rebuilds: AtomicUsize::new(0),
            concurrent: AtomicUsize::new(0),
            excluded: AtomicUsize::new(0),
            hits: AtomicUsize::new(0),
            built: AtomicUsize::new(0),
            rebuilt: AtomicUsize::new(0),
        });
        profile.window.fetch_add(1, Ordering::Relaxed);
        LoadoutReadCounts {
            local_rebuilds: profile.local_rebuilds.swap(0, Ordering::Relaxed),
            concurrent: profile.concurrent.swap(0, Ordering::Relaxed),
            excluded: profile.excluded.swap(0, Ordering::Relaxed),
            hits: profile.hits.swap(0, Ordering::Relaxed),
            built: profile.built.swap(0, Ordering::Relaxed),
            rebuilt: profile.rebuilt.swap(0, Ordering::Relaxed),
        }
    }
}
