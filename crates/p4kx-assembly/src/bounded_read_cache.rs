// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::num::NonZeroUsize;

/// Retains completed immutable inputs within an entry and payload budget.
pub(crate) struct BoundedReadCache<K, V> {
    values: HashMap<K, (usize, V)>,
    insertion_order: VecDeque<K>,
    retained_bytes: usize,
    max_entries: NonZeroUsize,
    max_bytes: usize,
}

impl<K, V> std::fmt::Debug for BoundedReadCache<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoundedReadCache")
            .field("entries", &self.values.len())
            .field("retained_bytes", &self.retained_bytes)
            .field("max_entries", &self.max_entries)
            .field("max_bytes", &self.max_bytes)
            .finish_non_exhaustive()
    }
}

impl<K: Copy + Eq + Hash, V> BoundedReadCache<K, V> {
    /// Starts an empty cache with the given entry and payload limits.
    pub(crate) fn new(max_entries: NonZeroUsize, max_bytes: usize) -> Self {
        Self {
            values: HashMap::new(),
            insertion_order: VecDeque::new(),
            retained_bytes: 0,
            max_entries,
            max_bytes,
        }
    }

    /// Borrows one retained input by its exact source key.
    pub(crate) fn get(&self, key: K) -> Option<&V> {
        self.values.get(&key).map(|(_, value)| value)
    }

    pub(crate) fn spare_payload_bytes(&self) -> Option<usize> {
        if self.values.len() >= self.max_entries.get() {
            return None;
        }
        let spare = self.max_bytes - self.retained_bytes;
        (spare > 0).then_some(spare)
    }

    #[cfg(feature = "verification")]
    pub(crate) fn len(&self) -> usize {
        self.values.len()
    }

    /// Reports admission after evicting the oldest entries as needed.
    pub(crate) fn insert(&mut self, key: K, bytes: usize, value: V) -> bool {
        self.insert_with_first_eviction(key, bytes, value, drop)
    }

    /// Passes the first evicted value to the caller and drops any further evictions in place.
    pub(crate) fn insert_with_first_eviction(
        &mut self,
        key: K,
        bytes: usize,
        value: V,
        on_first_eviction: impl FnOnce(V),
    ) -> bool {
        if bytes > self.max_bytes || self.values.contains_key(&key) {
            return false;
        }
        let mut on_first_eviction = Some(on_first_eviction);
        while self.values.len() >= self.max_entries.get()
            || self.retained_bytes > self.max_bytes - bytes
        {
            let Some(oldest) = self.insertion_order.pop_front() else {
                return false;
            };
            if let Some((old_bytes, old_value)) = self.values.remove(&oldest) {
                self.retained_bytes -= old_bytes;
                if let Some(release) = on_first_eviction.take() {
                    release(old_value);
                }
            }
        }
        self.values.insert(key, (bytes, value));
        self.insertion_order.push_back(key);
        self.retained_bytes += bytes;
        true
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use super::BoundedReadCache;

    #[test]
    fn retains_completed_inputs_within_both_limits() {
        let mut cache = BoundedReadCache::new(NonZeroUsize::MIN.saturating_add(1), 8);
        cache.insert(1, 2, "one");
        cache.insert(2, 2, "two");
        cache.insert(1, 1, "duplicate");
        assert_eq!(cache.get(1), Some(&"one"));
        cache.insert(3, 2, "three");
        assert_eq!(cache.get(1), None, "entry limit evicts the oldest key");
        assert_eq!(cache.get(2), Some(&"two"));
        cache.insert(4, 9, "over budget");
        assert_eq!(cache.get(4), None, "oversized input is outside the cache");
        assert_eq!(cache.get(3), Some(&"three"));
        cache.insert(5, 8, "five");
        assert_eq!(cache.get(2), None, "byte limit evicts multiple entries");
        assert_eq!(cache.get(3), None);
        assert_eq!(cache.get(5), Some(&"five"));
    }

    #[test]
    fn only_the_first_evicted_value_outlives_insertion() {
        let mut cache = BoundedReadCache::new(NonZeroUsize::MIN.saturating_add(1), 8);
        let first = Arc::new(1);
        let second = Arc::new(2);
        let oldest = Arc::downgrade(&first);
        let newer = Arc::downgrade(&second);
        cache.insert(1, 2, first);
        cache.insert(2, 2, second);

        let mut deferred = None;
        let inserted =
            cache.insert_with_first_eviction(3, 7, Arc::new(3), |old| deferred = Some(old));
        assert!(inserted, "the replacement fits after two evictions");
        assert!(
            cache.get(1).is_none(),
            "the entry limit evicts the oldest key"
        );
        assert!(
            cache.get(2).is_none(),
            "the byte limit requires a second eviction"
        );
        assert_eq!(cache.spare_payload_bytes(), Some(1));
        assert!(
            oldest.upgrade().is_some(),
            "the caller owns the oldest value"
        );
        assert!(
            newer.upgrade().is_none(),
            "the cache drops further evictions immediately"
        );
        drop(deferred);
        assert!(
            oldest.upgrade().is_none(),
            "the cache released its ownership"
        );
    }

    #[test]
    fn fresh_and_rejected_inserts_do_not_report_evictions() {
        let mut cache = BoundedReadCache::new(NonZeroUsize::MIN, 8);
        let mut evicted = None;
        let mut capture = |old| evicted = Some(old);
        assert!(
            cache.insert_with_first_eviction(1, 8, "one", &mut capture),
            "first entry fits"
        );
        assert!(
            !cache.insert_with_first_eviction(1, 1, "duplicate", &mut capture),
            "duplicate key"
        );
        assert!(
            !cache.insert_with_first_eviction(2, 9, "oversized", capture),
            "over budget"
        );
        assert_eq!(evicted, None);
        assert_eq!(cache.get(1), Some(&"one"));
    }
}
