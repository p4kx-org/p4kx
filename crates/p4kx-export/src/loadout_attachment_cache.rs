// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use p4kx_assembly::PortDefinitionPosition;

use super::{AlignmentDependency, AlignmentDependencyState, AlignmentRole, DirectAlignment};
use crate::catalog_query_session;
use crate::catalog_v3::catalog_item_alignment::{
    AttachmentDefinitionLink, AttachmentOwnerCoordinate, PortDefinitionLink,
};
use crate::loadout::alignment::AlignmentLookup;
use crate::{CatalogError, ExportAccountingError};

const MAX_RETAINED_SLOTS: usize = 16_384;

pub(super) struct AttachmentOwnerProjection {
    pub(super) state: AlignmentDependencyState,
    pub(super) owners: Option<Vec<AttachmentOwnerCoordinate>>,
}

enum ReachedAttachment {
    Cached,
    Local(AttachmentOwnerProjection),
}

/// Retains complete attachment coordinates for one Marker Loadout visit.
pub(crate) struct AttachmentOwnerCache {
    entries: BTreeMap<u32, Box<[AttachmentOwnerCoordinate]>>,
    remaining_slots: usize,
}

impl AttachmentOwnerCache {
    pub(crate) const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            remaining_slots: MAX_RETAINED_SLOTS,
        }
    }

    fn retain(&mut self, record: u32, projection: AttachmentOwnerProjection) -> ReachedAttachment {
        // Charge both the map entry and its retained coordinates, including empty projections.
        match projection {
            AttachmentOwnerProjection {
                state: AlignmentDependencyState::Complete,
                owners: Some(owners),
            } if owners.len() < self.remaining_slots => {
                self.remaining_slots -= owners.len() + 1;
                self.entries.insert(record, owners.into_boxed_slice());
                ReachedAttachment::Cached
            }
            _ => ReachedAttachment::Local(projection),
        }
    }
}

/// Resolves links while recording each owner's independently reached roles.
pub(crate) struct AttachmentAlignment<'owner, 'source> {
    direct: &'owner mut DirectAlignment<'source>,
    cache: &'owner mut AttachmentOwnerCache,
    reached: BTreeMap<u32, ReachedAttachment>,
}

impl<'owner, 'source> AttachmentAlignment<'owner, 'source> {
    pub(crate) const fn new(
        direct: &'owner mut DirectAlignment<'source>,
        cache: &'owner mut AttachmentOwnerCache,
    ) -> Self {
        Self {
            direct,
            cache,
            reached: BTreeMap::new(),
        }
    }

    pub(crate) fn dependencies(&self) -> Vec<AlignmentDependency> {
        let mut dependencies: Vec<AlignmentDependency> = self
            .direct
            .dependencies()
            .chain(
                self.reached
                    .iter()
                    .map(|(&record_index, result)| AlignmentDependency {
                        record_index,
                        role: AlignmentRole::Attachment,
                        state: match result {
                            ReachedAttachment::Cached => AlignmentDependencyState::Complete,
                            ReachedAttachment::Local(projection) => projection.state,
                        },
                    }),
            )
            .collect();
        dependencies.sort_unstable_by_key(|dependency| (dependency.record_index, dependency.role));
        dependencies
    }

    fn reach(&mut self, record: u32) -> Result<Option<&[AttachmentOwnerCoordinate]>, CatalogError> {
        let reached = match self.reached.entry(record) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let reached = if self.cache.entries.contains_key(&record) {
                    ReachedAttachment::Cached
                } else {
                    let projection = self.direct.reader.read_attachment_owners(record)?;
                    self.cache.retain(record, projection)
                };
                entry.insert(reached)
            }
        };
        match reached {
            ReachedAttachment::Cached => self
                .cache
                .entries
                .get(&record)
                .map(|owners| Some(owners.as_ref()))
                .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into()),
            ReachedAttachment::Local(projection) => Ok(projection.owners.as_deref()),
        }
    }
}

impl AlignmentLookup for AttachmentAlignment<'_, '_> {
    fn port(
        &mut self,
        position: PortDefinitionPosition,
    ) -> Result<PortDefinitionLink, CatalogError> {
        self.direct.port(position)
    }

    fn attachment(
        &mut self,
        record: u32,
        component: Option<usize>,
    ) -> Result<AttachmentDefinitionLink, CatalogError> {
        let Some(component) = component else {
            return Ok(AttachmentDefinitionLink::NotDeclared);
        };
        catalog_query_session::checkpoint(self.direct.reader.cancel)?;
        let Some(owners) = self.reach(record)? else {
            return Ok(AttachmentDefinitionLink::NotProjected);
        };
        let ordinal =
            u32::try_from(component).map_err(|_| ExportAccountingError::CounterOverflow)?;
        let Ok(index) = owners.binary_search_by_key(&ordinal, AttachmentOwnerCoordinate::ordinal)
        else {
            return Ok(AttachmentDefinitionLink::NotProjected);
        };
        let coordinate = *owners
            .get(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        self.direct.reader.bind_attachment_owner(record, coordinate)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AlignmentDependencyState, AttachmentOwnerCache, AttachmentOwnerProjection,
        ReachedAttachment,
    };

    #[test]
    fn only_complete_projections_within_the_budget_are_retained() {
        let mut cache = AttachmentOwnerCache::new();
        cache.remaining_slots = 1;
        for state in [
            AlignmentDependencyState::IncompleteProjection,
            AlignmentDependencyState::UnreadableBody,
        ] {
            let projection = AttachmentOwnerProjection {
                state,
                owners: Some(Vec::new()),
            };
            assert!(
                matches!(cache.retain(0, projection), ReachedAttachment::Local(_)),
                "incomplete and failed reads must stay local"
            );
        }
        let empty = || AttachmentOwnerProjection {
            state: AlignmentDependencyState::Complete,
            owners: Some(Vec::new()),
        };
        assert!(
            matches!(cache.retain(1, empty()), ReachedAttachment::Cached),
            "one slot admits a complete empty projection"
        );
        assert!(
            matches!(cache.retain(2, empty()), ReachedAttachment::Local(_)),
            "the next empty projection must not exceed the entry budget"
        );
        assert_eq!(
            cache.entries.keys().copied().collect::<Vec<_>>(),
            [1],
            "only the admitted Record remains cached"
        );
        assert_eq!(
            cache.remaining_slots, 0,
            "an empty projection still uses one slot"
        );
    }
}
