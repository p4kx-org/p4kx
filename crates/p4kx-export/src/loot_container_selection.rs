// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};

use p4kx_extraction::{CancelToken, Guid};

use crate::CatalogError;
use crate::catalog_query_session::checkpoint;
use crate::guid_text::{CatalogGuid, GuidText};
use crate::harvest_locations::{Objects, SelectedLocation};
use crate::loot_walk::{self, Placed, Summary};
use crate::starmap_walk::Opened;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ContainerKey<'source> {
    config: GuidText,
    container: &'source str,
    system: &'source str,
    object: Option<GuidText>,
}

impl<'source> ContainerKey<'source> {
    pub(super) fn new(
        config: Guid,
        container: &'source str,
        system: &'source str,
        object: Option<CatalogGuid>,
    ) -> Self {
        Self {
            config: CatalogGuid(config).text(),
            container,
            system,
            object: object.map(CatalogGuid::text),
        }
    }
}

pub(super) struct SelectedPlacement<'source> {
    pub(super) root: &'source Opened,
    pub(super) placed: &'source Placed,
    pub(super) location: SelectedLocation,
}

impl<'source> SelectedPlacement<'source> {
    pub(super) fn key(&self) -> ContainerKey<'source> {
        ContainerKey::new(
            self.placed.config,
            &self.placed.path,
            &self.root.system,
            self.location.result.ok(),
        )
    }
}

struct Occurrence<'source> {
    order: usize,
    root: &'source Opened,
    location: SelectedLocation,
}

impl Occurrence<'_> {
    fn scope(&self) -> (usize, &str, Option<Guid>) {
        (
            self.root.entry,
            &self.root.system,
            self.location.result.ok().map(CatalogGuid::get),
        )
    }
}

/// Walks each physical seed once and retains only the first occurrence of each canonical key.
pub(super) fn first_placements<'source>(
    opened: &'source [Opened],
    objects: &Objects<'_>,
    summaries: &'source HashMap<usize, Summary>,
    cancel: Option<&CancelToken>,
) -> Result<impl Iterator<Item = SelectedPlacement<'source>> + use<'source>, CatalogError> {
    let mut seeds = Vec::new();
    for (order, root) in opened.iter().enumerate() {
        checkpoint(cancel)?;
        if summaries
            .get(&root.entry)
            .is_none_or(|summary| summary.placed.is_empty() && summary.nested.is_empty())
        {
            continue;
        }
        seeds.push(Occurrence {
            order,
            root,
            location: objects.select_location(root.under),
        });
    }
    seeds.sort_unstable_by(|left, right| {
        left.scope()
            .cmp(&right.scope())
            .then(left.order.cmp(&right.order))
    });
    seeds.dedup_by(|left, right| left.scope() == right.scope());
    checkpoint(cancel)?;
    let mut selected = BTreeMap::new();
    for occurrences in seeds.chunk_by(|left, right| left.root.entry == right.root.entry) {
        let Some(first) = occurrences.first() else {
            continue;
        };
        for batch in loot_walk::placement_batches(first.root.entry, summaries) {
            checkpoint(cancel)?;
            for placed in batch {
                for occurrence in occurrences {
                    checkpoint(cancel)?;
                    select(&mut selected, occurrence, placed);
                }
            }
        }
    }
    Ok(selected.into_values().map(|(_, winner)| winner))
}

fn select<'source>(
    selected: &mut BTreeMap<ContainerKey<'source>, (usize, SelectedPlacement<'source>)>,
    occurrence: &Occurrence<'source>,
    placed: &'source Placed,
) {
    let candidate = SelectedPlacement {
        root: occurrence.root,
        placed,
        location: occurrence.location,
    };
    // Seed groups may interleave. Equal ordinals keep the first document in traversal order.
    match selected.entry(candidate.key()) {
        Entry::Vacant(slot) => {
            slot.insert((occurrence.order, candidate));
        }
        Entry::Occupied(mut slot) if occurrence.order < slot.get().0 => {
            slot.insert((occurrence.order, candidate));
        }
        Entry::Occupied(_) => {}
    }
}
