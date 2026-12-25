// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Shares equal immutable lists within one marker-only interaction snapshot.

use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, Mutex, Weak};

use p4kx_extraction::{ProvenanceMode, SourceUses};
use serde::{Serialize, Serializer};

use super::equivalence;
use super::{SourceArenaOutput, SourceField, SourceNode};
use crate::CatalogError;
use crate::export_evidence_lock;

/// A collision replaces one lookup candidate without changing any retained row.
const CACHE_SLOTS: u16 = 8192;

pub(crate) enum ArenaSlice<T> {
    Owned(Vec<T>),
    Shared(Arc<[T]>),
}

impl<T> From<Vec<T>> for ArenaSlice<T> {
    fn from(values: Vec<T>) -> Self {
        Self::Owned(values)
    }
}

impl<T> Deref for ArenaSlice<T> {
    type Target = [T];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Owned(values) => values,
            Self::Shared(values) => values,
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for ArenaSlice<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.deref().fmt(formatter)
    }
}

impl<T: Serialize> Serialize for ArenaSlice<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.deref().serialize(serializer)
    }
}

struct Candidates<T>(Box<[Option<Weak<[T]>>]>);

impl<T> Default for Candidates<T> {
    fn default() -> Self {
        Self(vec![None; usize::from(CACHE_SLOTS)].into_boxed_slice())
    }
}

impl<T> Candidates<T> {
    fn share(
        &mut self,
        key: u64,
        values: &mut ArenaSlice<T>,
        identical: impl FnOnce(&[T], &[T]) -> bool,
    ) {
        let index = usize::try_from(key % u64::from(CACHE_SLOTS));
        let Some(slot) = index.ok().and_then(|index| self.0.get_mut(index)) else {
            return;
        };
        let ArenaSlice::Owned(items) = values else {
            return;
        };
        if let Some(hit) = slot.as_ref().and_then(Weak::upgrade)
            && identical(items, &hit)
        {
            *values = ArenaSlice::Shared(hit);
            return;
        }
        let shared = Arc::from(std::mem::take(items));
        *slot = Some(Arc::downgrade(&shared));
        *values = ArenaSlice::Shared(shared);
    }
}

#[derive(Default)]
struct CandidatesByKind<'source> {
    fields: Candidates<SourceField<'source>>,
    nodes: Candidates<SourceNode<'source>>,
}

pub(crate) struct ArenaPool<'source> {
    inventory: SourceUses,
    candidates: Mutex<CandidatesByKind<'source>>,
}

impl<'source> ArenaPool<'source> {
    pub(crate) fn for_snapshot(sources: &SourceUses) -> Option<Self> {
        matches!(sources.provenance_mode(), ProvenanceMode::MarkersOnly).then(|| Self {
            inventory: sources.clone(),
            candidates: Mutex::default(),
        })
    }

    pub(crate) fn share(
        &self,
        sources: &SourceUses,
        arena: &mut SourceArenaOutput<'source>,
    ) -> Result<(), CatalogError> {
        if !self.inventory.is_same_inventory(sources)
            || (arena.fields.is_empty() && arena.values.is_empty())
        {
            return Ok(());
        }
        let mut candidates = export_evidence_lock::lock(&self.candidates)?;
        if !arena.fields.is_empty()
            && let Some(key) = equivalence::fields_key(&arena.fields)
        {
            candidates
                .fields
                .share(key, &mut arena.fields, equivalence::same_fields);
        }
        if !arena.values.is_empty()
            && let Some(key) = equivalence::nodes_key(&arena.values)
        {
            candidates
                .nodes
                .share(key, &mut arena.values, equivalence::same_nodes);
        }
        drop(candidates);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use p4kx_extraction::{EvidenceMode, SourceUses, SourceValue};

    use super::{ArenaPool, ArenaSlice, CACHE_SLOTS, Candidates, SourceArenaOutput, SourceNode};

    #[test]
    fn collisions_retain_rows_and_equal_candidates_reuse_the_slice() {
        let mut candidates = Candidates::default();
        let mut first = ArenaSlice::from(vec![1]);
        let mut next = ArenaSlice::from(vec![2]);
        let mut same = ArenaSlice::from(vec![2]);
        let collision = u64::from(CACHE_SLOTS);
        candidates.share(0, &mut first, PartialEq::eq);
        candidates.share(collision, &mut next, PartialEq::eq);
        candidates.share(collision, &mut same, PartialEq::eq);
        assert_eq!(&*first, &[1], "collision must leave earlier rows intact");
        assert_eq!(&*next, &[2], "distinct candidates must retain their values");
        let (ArenaSlice::Shared(left), ArenaSlice::Shared(right)) = (next, same) else {
            panic!("equal candidates should be shared");
        };
        assert!(
            Arc::ptr_eq(&left, &right),
            "equal lists should reuse storage"
        );
    }

    #[test]
    fn candidates_require_markers_from_the_same_inventory() -> Result<(), crate::CatalogError> {
        assert!(
            ArenaPool::for_snapshot(&SourceUses::new()).is_none(),
            "full proofs must remain independent"
        );
        let sources = SourceUses::for_field_projection(EvidenceMode::Checked);
        let other = SourceUses::for_field_projection(EvidenceMode::Checked);
        let pool = ArenaPool::for_snapshot(&sources).expect("marker inventory supports sharing");
        let create = |uses: &SourceUses| SourceArenaOutput {
            fields: Vec::new().into(),
            values: vec![SourceNode {
                value: uses.value(SourceValue::Null, &[], true),
                original_error: None,
            }]
            .into(),
        };
        let mut local = create(&sources);
        let mut foreign = create(&other);
        pool.share(&sources, &mut local)?;
        pool.share(&other, &mut foreign)?;
        assert!(
            matches!(local.values, ArenaSlice::Shared(_)),
            "local arena is eligible"
        );
        assert!(
            matches!(foreign.values, ArenaSlice::Owned(_)),
            "foreign proof must stay independent"
        );
        Ok(())
    }
}
