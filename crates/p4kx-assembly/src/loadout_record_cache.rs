// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::mem::{size_of, size_of_val};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

use p4kx_dataforge::{DataForge, DataForgeError, Record, RecordTree, Value};

use crate::bounded_read_cache::BoundedReadCache;

/// Reads a canonical tree when the original physical Record belongs to this reader.
pub trait LoadoutRecordReader: Sync {
    /// Returns the complete canonical result, or `None` when the input is outside this reader.
    ///
    /// # Errors
    /// Returns the original canonical construction error for an admitted Record.
    fn read<'read>(
        &'read self,
        record: &Record<'read>,
    ) -> Result<Option<Arc<RecordTree<'read>>>, DataForgeError>;
}

/// A query-owned cache of canonical Record trees from a single DataForge.
pub struct LoadoutRecordCache<'source> {
    forge: &'source DataForge<'source>,
    entries: Mutex<BoundedReadCache<u32, Arc<RecordTree<'source>>>>,
    seed_saturated: bool,
    #[cfg(feature = "verification")]
    profile: std::sync::OnceLock<profile::ReadProfile>,
}

impl<'source> LoadoutRecordCache<'source> {
    /// Limits retained trees by owner count and estimated owned storage.
    #[must_use]
    pub fn new(
        forge: &'source DataForge<'source>,
        max_entries: NonZeroUsize,
        max_bytes: usize,
    ) -> Self {
        Self {
            forge,
            entries: Mutex::new(BoundedReadCache::new(max_entries, max_bytes)),
            seed_saturated: false,
            #[cfg(feature = "verification")]
            profile: std::sync::OnceLock::new(),
        }
    }

    /// Reports whether seeding is open and both limits have spare capacity.
    /// A regular read can free space after an exact fit.
    #[must_use]
    pub fn has_seed_capacity(&mut self) -> bool {
        !self.seed_saturated
            && self
                .entries
                .get_mut()
                .is_ok_and(|entries| entries.spare_payload_bytes().is_some())
    }

    /// Reports whether an already decoded original tree was retained without eviction.
    /// Seeding stops once an eligible tree would exceed the cache limits.
    #[must_use]
    pub fn try_seed(&mut self, tree: RecordTree<'source>) -> bool {
        if self.seed_saturated {
            return false;
        }
        let Ok(entries) = self.entries.get_mut() else {
            return false;
        };
        let Some(spare_bytes) = entries.spare_payload_bytes() else {
            self.seed_saturated = true;
            return false;
        };
        let index = tree.record_index();
        if entries.get(index).is_some()
            || !self
                .forge
                .record(index)
                .is_some_and(|record| tree.is_from(&record))
        {
            return false;
        }
        let Some(bytes) = retained_bytes(&tree) else {
            return false;
        };
        if bytes > spare_bytes {
            self.seed_saturated = true;
            return false;
        }
        let inserted = entries.insert(index, bytes, Arc::new(tree));
        #[cfg(feature = "verification")]
        if inserted && let Some(profile) = self.profile.get() {
            profile.seed(index);
        }
        inserted
    }
}

impl LoadoutRecordReader for LoadoutRecordCache<'_> {
    fn read<'read>(
        &'read self,
        record: &Record<'read>,
    ) -> Result<Option<Arc<RecordTree<'read>>>, DataForgeError> {
        if !record.is_from(self.forge) {
            return Ok(None);
        }
        let index = record.index();
        if let Ok(entries) = self.entries.lock()
            && let Some(tree) = entries.get(index)
        {
            #[cfg(feature = "verification")]
            if let Some(profile) = self.profile.get() {
                profile.hit(index);
            }
            return Ok(Some(Arc::clone(tree)));
        }
        let Some(original) = self.forge.record(index) else {
            return Ok(None);
        };
        Ok(Some(self.cache_built(Arc::new(original.tree()?), drop)))
    }
}

impl<'source> LoadoutRecordCache<'source> {
    fn cache_built(
        &self,
        tree: Arc<RecordTree<'source>>,
        release: impl FnOnce(Arc<RecordTree<'source>>),
    ) -> Arc<RecordTree<'source>> {
        let index = tree.record_index();
        let mut first_evicted = None;
        #[cfg(feature = "verification")]
        let mut counted = false;
        if let Some(bytes) = retained_bytes(&tree)
            && let Ok(mut entries) = self.entries.lock()
        {
            if let Some(tree) = entries.get(index) {
                #[cfg(feature = "verification")]
                if let Some(profile) = self.profile.get() {
                    profile.built(index, true);
                    profile.concurrent();
                }
                return Arc::clone(tree);
            }
            #[cfg(feature = "verification")]
            let before = entries.len();
            let inserted =
                entries.insert_with_first_eviction(index, bytes, Arc::clone(&tree), |old| {
                    first_evicted = Some(old);
                });
            #[cfg(feature = "verification")]
            if inserted && let Some(profile) = self.profile.get() {
                profile.built(index, true);
                counted = true;
                profile.evicted(before + 1 - entries.len());
            }
            #[cfg(not(feature = "verification"))]
            let _ = inserted;
        }
        if let Some(old) = first_evicted {
            release(old);
        }
        #[cfg(feature = "verification")]
        if !counted && let Some(profile) = self.profile.get() {
            profile.built(index, false);
        }
        tree
    }
}

fn retained_bytes(tree: &RecordTree<'_>) -> Option<usize> {
    let mut bytes = Some(
        size_of_val(tree)
            .saturating_add(size_of_val(tree.fields()))
            .saturating_add(2 * size_of::<usize>()),
    );
    tree.root().visit_owned_values(|site| {
        bytes = bytes.and_then(|count| {
            let owned = match site.value() {
                Value::Struct(value) => size_of_val(value.fields()),
                Value::Array(values) => size_of_val(values.as_ref()),
                Value::Reference(reference) => {
                    let location = reference.location().map_or(0, |location| {
                        size_of_val(location)
                            .saturating_add(size_of_val(location.steps()))
                            .saturating_add(location.as_str().len())
                            .saturating_add(location.steps().len().saturating_mul(size_of::<u64>()))
                            .saturating_add(2 * size_of::<usize>())
                    });
                    size_of_val(reference.as_ref()).saturating_add(location)
                }
                Value::Error(_) => return None,
                _ => 0,
            };
            Some(count.saturating_add(owned))
        });
    });
    bytes
}

#[cfg(feature = "verification")]
#[path = "loadout_read_profile.rs"]
mod profile;
#[cfg(feature = "verification")]
pub use profile::LoadoutReadCounts;

#[cfg(test)]
#[path = "loadout_record_seed_tests.rs"]
mod seed_tests;
#[cfg(test)]
#[path = "loadout_record_cache_tests.rs"]
mod tests;
