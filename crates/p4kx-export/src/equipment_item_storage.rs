// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{Archive, CancelToken, DataForge, DataForgeEntry, Guid, RecordTree};
use serde::Serialize;

use super::owner_visit::EntityScope;
use super::rows::{Family, Projector, ReadOptions};
use super::{EquipmentVisitSummary, InventoryContainerDefinition, ItemDefinitionSelection};
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::tags::TagDeclarationFamily;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::catalog_item_components::item_definition::storage;
use crate::record_observation::RecordObservation;

#[path = "equipment_storage_fit.rs"]
mod fit;
#[path = "equipment_storage_measurements.rs"]
mod measurements;
#[path = "equipment_storage_paths.rs"]
mod paths;
#[path = "storage_field.rs"]
mod storage_field;
#[path = "equipment_storage_tags.rs"]
mod tags;
#[path = "equipment_storage_wire.rs"]
mod wire;

pub use fit::{
    StorageCheck, StorageComparison, StorageFootprint, StorageOrientation, StorageSpace,
};
pub use storage_field::StorageField;

pub use paths::StoragePathEnd;
pub use storage::{StorageComponent, StorageItem, StorageOccupancy};
pub use tags::{StorageTag, StorageTagEdge};

type Key = (Guid, u32);

fn key(source: &CanonicalRecordHeader<'_>) -> Option<Key> {
    Some((source.guid().into_value()?, *source.record_index().value()?))
}

/// Storage facts for one physical item. References borrow this visit's shared indexes.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ItemStorageRow<'row, 'item, 'container, 'tags> {
    /// Physical item, original components and all direct Tag references.
    pub item: &'row StorageItem<'item>,
    /// One optional target per Container component in original order.
    pub containers: Vec<Option<&'row InventoryContainerDefinition<'container>>>,
    /// Reachable Tag nodes and every original incoming edge, including repeated parents.
    pub hierarchy: Vec<StorageTag<'row, 'tags>>,
}

/// Selection and dependency coverage of the storage visit.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[must_use]
#[non_exhaustive]
pub struct ItemStorageSummary {
    /// Version of the item storage response.
    pub version: u32,
    /// Archive Build identity when available.
    #[serde(serialize_with = "crate::catalog_queries::query_build::serialize")]
    pub build: Option<p4kx_extraction::Build>,
    /// Physical item selection and row counts.
    pub items: EquipmentVisitSummary,
    /// Availability of the shared container definition table.
    pub container_availability: DatasetAvailability,
    /// Coverage of the shared container definition table.
    pub containers: CatalogRecordCoverage,
    /// Coverage of Tag declarations and root arrays.
    pub tags: CatalogRecordCoverage,
    /// Availability of Tag definitions.
    pub tag_availability: DatasetAvailability,
    /// Availability of Tag database roots.
    pub root_availability: DatasetAvailability,
    /// Original child or root references with no matching physical Tag.
    pub unresolved_tag_edges: usize,
}

/// Visits selected physical items with storage and Tag joins, without localization.
///
/// # Errors
/// Returns input, cancellation or callback errors. Publish only after successful completion.
pub fn visit_item_storage<E: From<CatalogError>>(
    archive: &Archive,
    selection: ItemDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&ItemStorageRow<'_, '_, '_, '_>) -> Result<(), E>,
) -> Result<ItemStorageSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_item_storage(selection, cancel, visit)
}

/// Visits item storage from a decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`visit_item_storage`] or an entry origin mismatch.
pub fn visit_item_storage_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: ItemDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&ItemStorageRow<'_, '_, '_, '_>) -> Result<(), E>,
) -> Result<ItemStorageSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_item_storage(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits storage and Tag ancestry for each selected item in this session.
    ///
    /// # Errors
    /// Returns the errors of [`visit_item_storage`].
    pub fn visit_item_storage<E: From<CatalogError>>(
        &self,
        selection: ItemDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&ItemStorageRow<'_, '_, '_, '_>) -> Result<(), E>,
    ) -> Result<ItemStorageSummary, E> {
        self.parsed(cancel)?
            .visit_item_storage(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Indexes shared definitions once and streams item storage in physical order.
    ///
    /// # Errors
    /// Returns the errors of [`visit_item_storage`].
    pub fn visit_item_storage<E: From<CatalogError>>(
        &self,
        selection: ItemDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&ItemStorageRow<'_, '_, '_, '_>) -> Result<(), E>,
    ) -> Result<ItemStorageSummary, E> {
        let (records, indices) = selection.parts();
        self.with_inventory_containers(CatalogRecordSelection::All, cancel, |containers| {
            let mut by_key = HashMap::new();
            for container in containers.rows() {
                checkpoint(cancel)?;
                if let Some(id) = key(container.source()) {
                    by_key.insert(id, container);
                }
            }
            self.with_tag_declarations(
                TagDeclarationFamily::All,
                CatalogRecordSelection::All,
                cancel,
                |tags| {
                    let graph = tags::Graph::new(&tags, cancel)?;
                    let items = self.visit_equipment_owners::<StorageRows, E>(
                        records,
                        EntityScope::Items(indices),
                        cancel,
                        |_, snapshot| {
                            for item in snapshot.rows() {
                                let containers = linked_containers(item, &by_key);
                                visit(&ItemStorageRow {
                                    item,
                                    containers,
                                    hierarchy: graph.ancestors(&item.tags, cancel)?,
                                })?;
                            }
                            Ok(())
                        },
                    )?;
                    Ok(ItemStorageSummary {
                        version: 1,
                        build: containers.build().cloned(),
                        items,
                        container_availability: containers.availability(),
                        containers: containers.coverage().clone(),
                        tags: tags.coverage.clone(),
                        tag_availability: graph.tag_availability,
                        root_availability: graph.root_availability,
                        unresolved_tag_edges: graph.unresolved,
                    })
                },
            )?
        })?
    }
}

fn linked_containers<'row, 'source>(
    item: &StorageItem<'_>,
    by_key: &HashMap<Key, &'row InventoryContainerDefinition<'source>>,
) -> Vec<Option<&'row InventoryContainerDefinition<'source>>> {
    item.components
        .value()
        .into_iter()
        .flatten()
        .filter_map(|component| {
            let StorageComponent::Container { configuration } = component else {
                return None;
            };
            let link = configuration
                .item_container_params()
                .and_then(|cell| cell.value());
            Some(link.and_then(|link| {
                let id = (link.guid().into_value()?, link.resolved_index()?);
                by_key.get(&id).copied()
            }))
        })
        .collect()
}

struct StorageRows;

impl Projector for StorageRows {
    type Row<'source> = StorageItem<'source>;
    const FAMILY: Family = Family::Items;

    fn read<'source>(
        _: &'source DataForge<'source>,
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        _: &ReadOptions<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Vec<Self::Row<'source>>>, CatalogError> {
        storage::read(tree, projection, admission, cancel)
    }
}
