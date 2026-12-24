// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use p4kx_extraction::{CancelToken, SourceUses, SourcedValue};

use super::document::{self, Database};
use super::graph::{self, BranchLink};
use super::relation::{CandidateInput, FragmentMatch, WeaponPlayerAnimationCandidate};
use super::scope::DatabaseScopes;
use super::sources::ActorBinding;
use crate::CatalogError;
use crate::catalog_read::original::PhysicalEntryRef;
use crate::catalog_v3::catalog_item_components::item_definition::WeaponAttachment;

pub(super) struct CandidateSelection<'read, 'source> {
    actors: &'read [ActorBinding],
    branches: BTreeMap<&'read PhysicalEntryRef, Vec<&'read BranchLink>>,
    weapons: &'read [WeaponAttachment<'source>],
    indices: BTreeMap<String, Vec<usize>>,
    sources: &'read SourceUses,
    cancel: Option<&'read CancelToken>,
}

impl<'read, 'source> CandidateSelection<'read, 'source> {
    pub(super) fn new(
        actors: &'read [ActorBinding],
        branches: &'read [BranchLink],
        weapons: &'read [WeaponAttachment<'source>],
        sources: &'read SourceUses,
        cancel: Option<&'read CancelToken>,
    ) -> Self {
        Self {
            actors,
            branches: graph::by_database(branches),
            weapons,
            indices: weapons_by_tag(weapons),
            sources,
            cancel,
        }
    }

    pub(super) fn visit<E: From<CatalogError>>(
        &self,
        edge: &BranchLink,
        target: &PhysicalEntryRef,
        database: &Database,
        scope: &DatabaseScopes,
        fragments: &[FragmentMatch],
        visit: &mut impl FnMut(WeaponPlayerAnimationCandidate) -> Result<(), E>,
    ) -> Result<(), E> {
        let actors = self
            .actors
            .iter()
            .filter(|actor| reachable(actor, &edge.source, &self.branches));
        for actor in actors {
            for option in &database.options {
                document::check_cancel(self.cancel)?;
                let tags = graph::attribute(
                    &option.attributes,
                    document::OPTION_TAGS,
                    &option.position,
                    self.sources,
                )?;
                for index in selected_weapons(&tags, &self.indices) {
                    let Some(weapon) = self.weapons.get(index) else {
                        continue;
                    };
                    let input = CandidateInput {
                        weapon,
                        actor: &actor.record,
                        component: &actor.component,
                        edge,
                        target_id: target,
                        target_scope: scope,
                        option,
                        fragment_results: fragments,
                    };
                    if let Some(candidate) = input.project(&tags, self.sources)? {
                        visit(candidate)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn reachable(
    actor: &ActorBinding,
    selected: &PhysicalEntryRef,
    edges: &BTreeMap<&PhysicalEntryRef, Vec<&BranchLink>>,
) -> bool {
    let mut pending = actor.database.source.iter().collect::<Vec<_>>();
    let mut visited = BTreeSet::new();
    while let Some(next) = pending.pop() {
        if next == selected {
            return true;
        }
        if !visited.insert(next) {
            continue;
        }
        pending.extend(
            edges
                .get(next)
                .into_iter()
                .flatten()
                .filter_map(|edge| edge.target.source.as_ref()),
        );
    }
    false
}

fn weapons_by_tag(weapons: &[WeaponAttachment<'_>]) -> BTreeMap<String, Vec<usize>> {
    let mut names = BTreeMap::<_, Vec<_>>::new();
    for (index, weapon) in weapons.iter().enumerate() {
        if let Some(tags) = weapon.tags.value() {
            for tag in tags.split_whitespace().filter(|tag| tag.is_ascii()) {
                let positions = names.entry(tag.to_ascii_lowercase()).or_default();
                if positions.last() != Some(&index) {
                    positions.push(index);
                }
            }
        }
    }
    names
}

fn selected_weapons(
    option: &SourcedValue<String>,
    indices: &BTreeMap<String, Vec<usize>>,
) -> BTreeSet<usize> {
    option
        .value()
        .into_iter()
        .flat_map(|value| value.split('+'))
        .flat_map(|tag| {
            indices
                .get(&tag.trim().to_ascii_lowercase())
                .into_iter()
                .flatten()
                .copied()
        })
        .collect()
}
