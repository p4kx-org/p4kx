// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::slice::from_ref;

use p4kx_extraction::{
    Archive, CancelToken, EvidenceMode, SourceUse, SourceUses, SourceValue, SourcedValue,
};
use rayon::prelude::*;

use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::EntryCapture;
use crate::catalog_rows::staged::StagedCatalogTable;
use crate::contract_loot::{LootContainer, TagCount};
use crate::export_ledger::ExportLedger;
use crate::guid_text::CatalogGuid;
use crate::harvest_locations::{Objects, SelectedLocation};
use crate::loot_soc_source::Counted as Tags;
use crate::loot_unreadable::{Unreadable, UnreadableContainer};
use crate::loot_walk::{Explored, Placed, PlacedTarget, Summary, explore, path_of};
use crate::starmap_index::Index;
use crate::starmap_walk::Opened;
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "loot_parent_origin.rs"]
mod parent_origin;
use parent_origin::ParentOrigins;

#[path = "loot_record_admission.rs"]
pub(crate) mod admission;

#[path = "loot_ancestor_resolution.rs"]
mod ancestor_resolution;

#[path = "loot_container_query_read.rs"]
mod scoped;
pub(crate) use scoped::{read_physical_container, select_physical};

#[path = "loot_container_list_read.rs"]
mod list;
pub(crate) use list::read_all;

#[path = "loot_system_origin.rs"]
mod system_origin;

use system_origin::SystemOrigins;

#[cfg(test)]
#[path = "loot_system_walk_tests.rs"]
mod system_walk_tests;

#[path = "loot_container_selection.rs"]
mod selection;

use selection::SelectedPlacement;

/// The loot containers found and what could not be read or used while looking for them.
pub(crate) struct Located {
    pub(crate) ledger: ExportLedger,
    pub(crate) containers: Vec<LootContainer>,
    pub(crate) original_documents: StagedCatalogTable,
    /// The containers and entity files that cannot be read, ordered by path.
    pub(crate) unreadable: Vec<UnreadableContainer>,
    /// The entity files that name several different containers or configs, as `container: file`,
    /// ordered.
    pub(crate) several: Vec<String>,
}

/// Returns the containers that carry a multi config in or below the containers `opened`, each
/// with the starmap object the root container hangs below. A container is followed through the
/// containers its entities place (`objectContainer`) and read once, in parallel; one placed below
/// several roots gives a row for each root. The rows are ordered by config, container, system and
/// object.
pub(crate) fn locate(
    archive: &Archive,
    opened: &[Opened],
    objects: &Objects<'_>,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
) -> Result<Located, CatalogError> {
    let index = Index::new(archive);
    let Explored {
        summaries,
        mut ledger,
        original_documents,
    } = explore(archive, &index, opened, cancel, capture)?;
    let projected = project(
        archive, &index, opened, objects, cancel, capture, &summaries,
    )?;
    ledger.merge(projected.ledger);
    checkpoint(cancel)?;
    ledger.inventory(Kind::LootContainers);
    Ok(Located {
        ledger,
        containers: projected.containers,
        original_documents,
        unreadable: projected.unreadable,
        several: projected.several,
    })
}

struct Projected {
    ledger: ExportLedger,
    containers: Vec<LootContainer>,
    unreadable: Vec<UnreadableContainer>,
    several: Vec<String>,
}

fn project(
    archive: &Archive,
    index: &Index<'_>,
    opened: &[Opened],
    objects: &Objects<'_>,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
    summaries: &HashMap<usize, Summary>,
) -> Result<Projected, CatalogError> {
    let counted_targets = summaries
        .values()
        .flat_map(|summary| summary.placed.iter())
        .filter_map(|placed| placed.target.entry());
    let (tags, ledger) = read_tags(archive, counted_targets, cancel, capture)?;
    checkpoint(cancel)?;
    let mut systems = SystemOrigins::try_new(archive, capture, index)?;
    let mut parents = ParentOrigins::new(objects, capture.source_uses());
    let containers = rows(
        selection::first_placements(opened, objects, summaries, cancel)?,
        &tags,
        capture.source_uses(),
        cancel,
        |root, location| {
            let system = systems.project(root)?;
            let object = parents.project(root, location, &system)?;
            Ok(PlacementValues { system, object })
        },
    )?;
    checkpoint(cancel)?;
    Ok(Projected {
        ledger,
        containers,
        unreadable: unreadable(archive, summaries, &tags),
        several: several(archive, summaries),
    })
}

struct PlacementValues {
    system: SourcedValue<String>,
    object: SourcedValue<CatalogGuid>,
}

fn rows<'source>(
    selected: impl Iterator<Item = SelectedPlacement<'source>>,
    tags: &HashMap<usize, Tags>,
    sources: &SourceUses,
    cancel: Option<&CancelToken>,
    mut placement: impl FnMut(&Opened, SelectedLocation) -> Result<PlacementValues, CatalogError>,
) -> Result<Vec<LootContainer>, CatalogError> {
    selected
        .map(
            |SelectedPlacement {
                 root,
                 placed,
                 location,
             }| {
                checkpoint(cancel)?;
                row(
                    placed,
                    placement(root, location)?,
                    placed.target.entry().and_then(|entry| tags.get(&entry)),
                    sources,
                )
            },
        )
        .collect()
}

/// Returns the unreadable sources and unresolved targets, ordered by path and reason.
fn unreadable(
    archive: &Archive,
    summaries: &HashMap<usize, Summary>,
    tags: &HashMap<usize, Tags>,
) -> Vec<UnreadableContainer> {
    let read = summaries.iter().filter_map(|(&entry, summary)| {
        summary.unreadable.map(|reason| UnreadableContainer {
            path: path_of(archive, entry).to_owned(),
            reason,
        })
    });
    let counted = tags.iter().filter_map(|(&entry, read)| {
        read.tags.as_ref().err().map(|&reason| UnreadableContainer {
            path: path_of(archive, entry).to_owned(),
            reason,
        })
    });
    let missing = summaries
        .values()
        .flat_map(|summary| summary.placed.iter())
        .filter_map(|placed| {
            let reason = match placed.target {
                PlacedTarget::Resolved(_) | PlacedTarget::VerifiedMissing => return None,
                PlacedTarget::Missing => Unreadable::MissingFromArchive,
                PlacedTarget::Ambiguous => Unreadable::AmbiguousContainer,
            };
            Some(UnreadableContainer {
                path: placed.path.clone(),
                reason,
            })
        });
    let mut found: Vec<UnreadableContainer> = read.chain(counted).chain(missing).collect();
    found.sort_by_cached_key(ToString::to_string);
    found.dedup();
    found
}

fn several(archive: &Archive, summaries: &HashMap<usize, Summary>) -> Vec<String> {
    let mut files: Vec<String> = summaries
        .iter()
        .flat_map(|(&entry, summary)| {
            summary
                .several
                .iter()
                .map(move |file| format!("{}: {file}", path_of(archive, entry)))
        })
        .collect();
    files.sort_unstable();
    files
}

fn row(
    placed: &Placed,
    placement: PlacementValues,
    tags: Option<&Tags>,
    sources: &SourceUses,
) -> Result<LootContainer, CatalogError> {
    let entity_count = count_value(placed, tags, sources)?;
    let tag_counts = project_tag_counts(&entity_count, tags, sources)?;
    Ok(LootContainer {
        multi_config_guid: sources.value_with_origins(
            SourceValue::Present(CatalogGuid(placed.config)),
            &[&placed.config_origin],
        )?,
        container: sources.value_with_origins(
            SourceValue::Present(placed.path.clone()),
            &[&placed.path_origin],
        )?,
        system: placement.system,
        starmap_object_guid: placement.object,
        entity_count,
        tag_counts,
    })
}

fn project_tag_counts(
    survey: &SourcedValue<u32>,
    tags: Option<&Tags>,
    sources: &SourceUses,
) -> Result<SourcedValue<Vec<TagCount>>, CatalogError> {
    let mut rows = Vec::new();
    if let Some(read) = tags
        && let Ok(counts) = &read.tags
    {
        rows.try_reserve(counts.by_tag.len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for (&guid, &count) in &counts.by_tag {
            let uses: &[SourceUse] = match sources.evidence_mode() {
                EvidenceMode::ValuesOnly => &[],
                EvidenceMode::Checked => from_ref(
                    read.first_tag_uses
                        .get(&guid)
                        .ok_or(ExportAccountingError::ConflictingSourceDatum)?,
                ),
            };
            rows.push(TagCount {
                tag_guid: sources.value(SourceValue::Present(CatalogGuid(guid)), uses, true),
                entities: survey.map_ref(|_| count),
            });
        }
        rows.sort_by_cached_key(|row| row.tag_guid.value().copied().map(CatalogGuid::text));
    }
    Ok(survey.map_ref(|_| rows))
}

fn count_value(
    placed: &Placed,
    tags: Option<&Tags>,
    sources: &SourceUses,
) -> Result<SourcedValue<u32>, CatalogError> {
    if let Some(read) = tags {
        let value = read.tags.as_ref().map_or(SourceValue::Unreadable, |tags| {
            SourceValue::Present(tags.entities)
        });
        return Ok(sources.value_with_origins(value, &[&placed.path_origin, &read.origin])?);
    }
    if matches!(placed.target, PlacedTarget::VerifiedMissing) {
        return Ok(sources.value_with_origins(SourceValue::Absent, &[&placed.path_origin])?);
    }
    let incomplete = sources.origin(&[], false);
    Ok(sources.value_with_origins(SourceValue::Unreadable, &[&placed.path_origin, &incomplete])?)
}

/// Counts entities and tags after deduplicating the requested physical containers.
fn read_tags(
    archive: &Archive,
    entries: impl Iterator<Item = usize>,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
) -> Result<(HashMap<usize, Tags>, ExportLedger), CatalogError> {
    let mut entries: Vec<usize> = entries.collect();
    entries.sort_unstable();
    entries.dedup();
    let reads: Vec<_> = entries
        .par_iter()
        .filter(|_| !cancel.is_some_and(CancelToken::is_cancelled))
        .map(|&entry| {
            crate::loot_soc_source::read(archive, entry, cancel, capture).map(|read| (entry, read))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut ledger = ExportLedger::default();
    let mut tags = HashMap::with_capacity(reads.len());
    for (entry, (counted, observed)) in reads {
        tags.insert(entry, counted);
        ledger.merge(observed);
    }
    Ok((tags, ledger))
}

#[cfg(test)]
#[path = "loot_container_row_tests.rs"]
mod tests;
