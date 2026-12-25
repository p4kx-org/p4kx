// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::sync::Arc;

use p4kx_assembly::{ArchiveFiles, Entities, LoadoutResolver};
use p4kx_extraction::{Archive, DataForge, DataForgeError, Guid, Record, TreeBuilder};

use crate::digest::Digest;
use crate::entity_selection::{self, Selected};
use crate::guid_text::CatalogGuid;
use crate::item_variant::{self, ItemKey};
use crate::playability_rules::{self, Evidence};
use crate::record_fields;
use crate::variants::{self, Candidate, ShipKey, VariantMember};
use crate::{Kind, VariantSummary, item, item_stats, ship};

/// The variant groups of the ships and items of a DataForge (ADR-0066): which entity is the base
/// of which, found with the rule the catalog's `variantOf` follows, without building a catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariantGroups {
    bases: HashMap<Guid, Guid>,
    variants: HashMap<Guid, Vec<Guid>>,
    summary: VariantSummary,
}

impl VariantGroups {
    /// Returns the GUID of the base of the group the entity `guid` is a variant in, `None` for a
    /// base and for an entity alone in its group.
    #[must_use]
    pub fn base_of(&self, guid: Guid) -> Option<Guid> {
        self.bases.get(&guid).copied()
    }

    /// Returns the variants of the base `base`, in no particular order; empty for any other
    /// entity.
    #[must_use]
    pub fn variants_of(&self, base: Guid) -> &[Guid] {
        self.variants.get(&base).map_or(&[], Vec::as_slice)
    }

    /// Returns the number of groups and variants of the ships and ground vehicles and of the
    /// items.
    #[must_use]
    pub const fn summary(&self) -> VariantSummary {
        self.summary
    }

    /// Returns whether no entity is a variant.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bases.is_empty()
    }

    fn add<K>(&mut self, bases: Vec<Option<VariantMember>>, candidates: &[Candidate<'_, K>]) {
        for (candidate, base) in candidates.iter().zip(bases) {
            if let Some(base) = base {
                let member = candidate.member.guid.0;
                let base = base.guid.0;
                self.bases.insert(member, base);
                self.variants.entry(base).or_default().push(member);
            }
        }
    }
}

enum Pick<'f> {
    Ship(Candidate<'f, ShipKey>),
    Item(Candidate<'f, ItemKey<'f>>),
}

struct Stopped;

// A job keeps its decoded vehicle implementations until its resolver is dropped.
const MAX_RECORDS_PER_JOB: usize = 256;

/// Reads the variant groups of the ships and items of `forge` in parallel.
///
/// Reads vehicle implementations from `archive` and skips unreadable Records. Repaired XML
/// can supply a grouping key even when the checked catalog rejects it. Returns `None` on stop.
#[must_use]
pub fn read_variant_groups(
    archive: &Archive,
    forge: &DataForge<'_>,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<VariantGroups> {
    use rayon::iter::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};

    if stop() {
        return None;
    }
    let files = ArchiveFiles::new(archive);
    let entities = Arc::new(Entities::new(forge));
    let records: Vec<Record<'_>> = forge.records().collect();
    if stop() {
        return None;
    }
    let (evidence, _unreadable) = Evidence::read(&records);
    let readers = || {
        let vehicles = LoadoutResolver::with_entities(Arc::clone(&entities)).with_files(&files);
        (TreeBuilder::new(), vehicles)
    };
    let picked: Result<Vec<Pick<'_>>, Stopped> = records
        .par_iter()
        .with_max_len(MAX_RECORDS_PER_JOB)
        .map_init(readers, |(trees, vehicles), record| {
            if stop() {
                return Err(Stopped);
            }
            Ok(pick(forge, &evidence, trees, vehicles, record)
                .ok()
                .flatten())
        })
        .filter_map(Result::transpose)
        .collect();
    let mut ship_candidates = Vec::new();
    let mut item_candidates = Vec::new();
    for pick in picked.ok()? {
        match pick {
            Pick::Ship(candidate) => ship_candidates.push(candidate),
            Pick::Item(candidate) => item_candidates.push(candidate),
        }
    }
    let mut groups = VariantGroups::default();
    let (bases, ships) = variants::group(&ship_candidates);
    groups.add(bases, &ship_candidates);
    let (bases, items) = variants::group(&item_candidates);
    groups.add(bases, &item_candidates);
    groups.summary = VariantSummary { ships, items };
    Some(groups)
}

fn pick<'f>(
    forge: &'f DataForge<'f>,
    evidence: &Evidence,
    trees: &mut TreeBuilder<'f>,
    vehicles: &mut LoadoutResolver<'f>,
    record: &Record<'f>,
) -> Result<Option<Pick<'f>>, DataForgeError> {
    let Some(Selected::Entity(kind @ (Kind::Ships | Kind::Items))) =
        entity_selection::select(record, None)?
    else {
        return Ok(None);
    };
    let tree = trees.build(record)?;
    let member = VariantMember {
        guid: CatalogGuid(tree.guid()),
        record_index: tree.record_index(),
    };
    let class_name = record_fields::class_name(&tree);
    if kind == Kind::Ships {
        let Ok(Some(implementation)) = vehicles.read_vehicle_tree(record, &tree) else {
            return Ok(None);
        };
        let Ok(digest) = implementation.complete_structure_digest() else {
            return Ok(None);
        };
        let vehicle = record_fields::component(&tree, ship::VEHICLE_COMPONENT);
        let definition = record_fields::text(vehicle, "vehicleDefinition");
        return Ok(Some(Pick::Ship(Candidate {
            member,
            class_name,
            playability: playability_rules::ship(&tree, vehicle, evidence),
            key: ShipKey::from_read(definition, Some(Digest::from_bytes(digest))),
        })));
    }
    let key = item_variant::component_key(&tree).and_then(|components| {
        let stats = item_stats::read(&tree, forge, trees);
        components.with_stats(stats.as_ref())
    });
    Ok(Some(Pick::Item(Candidate {
        member,
        class_name,
        playability: item::playability(&tree),
        key,
    })))
}
