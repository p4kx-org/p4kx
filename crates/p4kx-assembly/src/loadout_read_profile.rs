// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
}

pub(super) struct ReadProfile {
    seen: Box<[AtomicBool]>,
    hits: AtomicUsize,
    built: AtomicUsize,
    rebuilt: AtomicUsize,
}

impl ReadProfile {
    pub(super) fn hit(&self) {
        self.hits.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn built(&self, index: u32) {
        self.built.fetch_add(1, Ordering::Relaxed);
        if let Ok(index) = usize::try_from(index)
            && let Some(seen) = self.seen.get(index)
            && seen.swap(true, Ordering::Relaxed)
        {
            self.rebuilt.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl LoadoutRecordCache<'_> {
    /// Starts profiling on first use and drains the counters between completed windows.
    #[must_use]
    pub fn take_read_counts(&self) -> LoadoutReadCounts {
        let profile = self.profile.get_or_init(|| ReadProfile {
            seen: (0..self.forge.record_count())
                .map(|_| AtomicBool::new(false))
                .collect(),
            hits: AtomicUsize::new(0),
            built: AtomicUsize::new(0),
            rebuilt: AtomicUsize::new(0),
        });
        LoadoutReadCounts {
            hits: profile.hits.swap(0, Ordering::Relaxed),
            built: profile.built.swap(0, Ordering::Relaxed),
            rebuilt: profile.rebuilt.swap(0, Ordering::Relaxed),
        }
    }
}
