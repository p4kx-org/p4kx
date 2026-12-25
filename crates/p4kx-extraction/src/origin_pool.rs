// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;
use std::sync::{Arc, OnceLock};

use super::refs::OriginRefs;
use crate::ProvenanceMode;

/// One inventory's immutable origin states, independent of its registered inputs.
#[derive(Default)]
pub(crate) struct OriginPool {
    full: States<OnceLock<Arc<Summary>>>,
    complete: OnceLock<Arc<BoundFields>>,
    incomplete: OnceLock<Arc<BoundFields>>,
    markers: States<OnceLock<Arc<BoundFields>>>,
    unassessed: OnceLock<Arc<BoundFields>>,
}

impl fmt::Debug for OriginPool {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("OriginPool").finish_non_exhaustive()
    }
}

#[derive(Default)]
struct States<T> {
    encrypted: T,
    partial_encrypted: T,
    clear: T,
    unknown: T,
    partial_unknown: T,
}

impl<T> States<T> {
    fn select(&self, encrypted: Option<bool>, complete: bool) -> &T {
        match (encrypted, complete) {
            (Some(true), true) => &self.encrypted,
            (Some(true), false) => &self.partial_encrypted,
            (Some(false), true) => &self.clear,
            (None, true) => &self.unknown,
            (None, false) => &self.partial_unknown,
            (Some(false), false) => {
                unreachable!("unencrypted origin requires complete contributors")
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Summary {
    pub(super) contains_encrypted_source: Option<bool>,
    pub(super) source_set_complete: bool,
    pub(super) mode: ProvenanceMode,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct BoundFields {
    pub(super) summary: Arc<Summary>,
    pub(super) source_uses_refs: OriginRefs,
}

impl OriginPool {
    pub(super) fn unassessed(&self) -> Arc<BoundFields> {
        Arc::clone(self.unassessed.get_or_init(|| {
            Arc::new(BoundFields {
                summary: Arc::new(Summary {
                    contains_encrypted_source: None,
                    source_set_complete: false,
                    mode: ProvenanceMode::MarkersOnly,
                }),
                source_uses_refs: OriginRefs::Unassessed,
            })
        }))
    }

    pub(super) fn markers(
        &self,
        contains_encrypted_source: Option<bool>,
        source_set_complete: bool,
    ) -> Arc<BoundFields> {
        let slot = self
            .markers
            .select(contains_encrypted_source, source_set_complete);
        Arc::clone(slot.get_or_init(|| {
            Arc::new(BoundFields {
                summary: Arc::new(Summary {
                    contains_encrypted_source,
                    source_set_complete,
                    mode: ProvenanceMode::MarkersOnly,
                }),
                source_uses_refs: OriginRefs::Flat(Box::default()),
            })
        }))
    }

    pub(super) fn full(
        &self,
        contains_encrypted_source: Option<bool>,
        source_set_complete: bool,
        source_uses_refs: OriginRefs,
    ) -> Arc<BoundFields> {
        let slot = self
            .full
            .select(contains_encrypted_source, source_set_complete);
        let empty = matches!(&source_uses_refs, OriginRefs::Flat(refs) if refs.is_empty());
        let build = || {
            Arc::new(BoundFields {
                summary: Arc::clone(slot.get_or_init(|| {
                    Arc::new(Summary {
                        contains_encrypted_source,
                        source_set_complete,
                        mode: ProvenanceMode::Full,
                    })
                })),
                source_uses_refs,
            })
        };
        if !empty {
            return build();
        }
        debug_assert_eq!(
            contains_encrypted_source,
            source_set_complete.then_some(false),
            "an empty source set only reports encryption certainty through completeness"
        );
        let cache = if source_set_complete {
            &self.complete
        } else {
            &self.incomplete
        };
        Arc::clone(cache.get_or_init(build))
    }

    // Only the issuing inventory holds the same state allocation. Equality compares contents.
    pub(super) fn owns(&self, fields: &Arc<BoundFields>) -> bool {
        let summary = &fields.summary;
        let encrypted = summary.contains_encrypted_source;
        let complete = summary.source_set_complete;
        match summary.mode {
            ProvenanceMode::Full => self
                .full
                .select(encrypted, complete)
                .get()
                .is_some_and(|local| Arc::ptr_eq(local, summary)),
            ProvenanceMode::MarkersOnly => {
                let slot = if matches!(fields.source_uses_refs, OriginRefs::Unassessed) {
                    &self.unassessed
                } else {
                    self.markers.select(encrypted, complete)
                };
                slot.get().is_some_and(|local| Arc::ptr_eq(local, fields))
            }
        }
    }
}
