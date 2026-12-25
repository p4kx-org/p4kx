// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForge, DataForgeEntry, RecordTree};

use super::Item;
use super::read;
use super::rows::{Family, Projector, ReadOptions};
use super::snapshot::{EquipmentSnapshot, ItemSnapshot};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::catalog_item_components::definition_read;
use crate::catalog_v3::catalog_item_components::item_definition::DefinitionFields;
use crate::record_observation::RecordObservation;
use crate::variant_use_sets::VariantSourceUseSets;
use crate::{CatalogError, ExportAccountingError, Kind, item, item_variant_survey};

super::record_query::values!(Items, Item<'_>, with_items);

/// Supplies selected physical Items with variants from the unfiltered Item candidate scope.
/// Fleet-derived mount counts require a vehicle survey and can have the unreadable state.
///
/// # Errors
/// Returns input, source-evidence, Archive-change or cancellation errors.
pub fn with_items<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ItemSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    read::with_archive::<Items, _>(
        archive,
        None,
        selection,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
        |snapshot| inspect_item(snapshot, inspect),
    )?
}

/// Supplies selected canonical Items from a decoded Entry of this Archive.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_items_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ItemSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    read::with_archive::<Items, _>(
        archive,
        Some(entry),
        selection,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
        |snapshot| inspect_item(snapshot, inspect),
    )?
}

impl CatalogQuerySession<'_> {
    /// Supplies selected canonical Items while reusing this session.
    ///
    /// # Errors
    /// Returns query, source-evidence, Archive-change or cancellation errors.
    pub fn with_items<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ItemSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?.with_items(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies selected canonical Items while reusing this parsed DataForge.
    ///
    /// # Errors
    /// Returns query, source-evidence, Archive-change or cancellation errors.
    pub fn with_items<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ItemSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            read::with_parsed::<Items, _>(
                archive,
                entry,
                forge,
                selection,
                &[],
                cancel,
                |snapshot| inspect_item(snapshot, inspect),
            )?
        })
    }

    #[cfg(test)]
    pub(crate) fn with_item_variant_witness<T>(
        &self,
        selection: CatalogRecordSelection,
        inspect: impl FnOnce(ItemSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        use crate::catalog_query_session::CatalogQuerySource;

        self.project(None, |archive, source, forge| {
            read::with_parsed::<Items, _>(
                archive,
                CatalogQuerySource::full_for_test(source.entry()),
                forge,
                selection,
                &[],
                None,
                |snapshot| inspect_item(snapshot, inspect),
            )?
        })
    }

    pub(crate) fn with_reduced_items<T, E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl for<'scope> FnOnce(
            &'scope Archive,
            &'scope OriginalCatalogInput<'scope, 'scope>,
            ReducedItems<'scope>,
        ) -> Result<T, E>,
    ) -> Result<T, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            checkpoint(cancel)?;
            let query = read::Query {
                archive,
                entry,
                forge,
                selection: CatalogRecordSelection::All,
                languages: &[],
                cancel,
            };
            let mut groups = query.owner_groups(Family::Items, None, None)?;
            let mut owners = Vec::new();
            groups.fill(&mut owners, cancel)?;
            let localized = query.localization(Family::Items, !owners.is_empty(), &[])?;
            let origins = entry.with_texts(archive, localized.sources())?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let texts = localized.parse()?;
            let registry = CatalogTextRegistry::default();
            let projection =
                CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Items);
            let read::ProjectedRows {
                mut rows,
                mut coverage,
            } = query.project_scope::<Items>(&projection, groups, owners, None)?;
            Items::finish(&input, &mut rows, &mut coverage, cancel)?;
            VariantSourceUseSets::from_decisions(rows.iter().map(|item| &item.variant_of))?;
            let items = ReducedItems {
                availability: Family::Items.availability(forge, rows.len()),
                rows,
                coverage,
            };
            let result = inspect(archive, &input, items)?;
            origins.uses.finish_with(|| checkpoint(cancel))?;
            Ok(result)
        })
    }
}

fn inspect_item<T>(
    snapshot: EquipmentSnapshot<'_, Item<'_>>,
    inspect: impl FnOnce(ItemSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    let sets =
        VariantSourceUseSets::from_decisions(snapshot.rows().iter().map(|item| &item.variant_of))?;
    Ok(inspect(snapshot.with_variant_sets(sets)))
}

/// One reduced Item scope projected in the caller's original open inventory.
pub(crate) struct ReducedItems<'source> {
    pub(crate) rows: Vec<Item<'source>>,
    pub(crate) availability: DatasetAvailability,
    pub(crate) coverage: CatalogRecordCoverage,
}

/// Supplies an empty mount index only when the original archive has no eligible vehicles.
pub(super) fn verified_empty_mounts(
    input: &OriginalCatalogInput<'_, '_>,
    has_items: bool,
    cancel: Option<&CancelToken>,
) -> Result<Option<crate::default_mount_editability::DefaultMountIndex>, CatalogError> {
    Ok(
        (has_items && item::no_vehicle_sources(input.forge(), cancel)?).then(|| {
            crate::default_mount_editability::DefaultMountIndex::for_provenance(
                input.origins().uses.provenance_mode(),
            )
        }),
    )
}

pub(super) struct Items;

impl Projector for Items {
    type Row<'source> = Item<'source>;
    const FAMILY: Family = Family::Items;

    fn read<'source>(
        _: &'source DataForge<'source>,
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        _: &ReadOptions<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Vec<Self::Row<'source>>>, CatalogError> {
        let read = definition_read::with_definition(
            tree,
            projection,
            admission,
            DefinitionFields::Presentation,
            cancel,
            |definition, originals| item::item(tree, definition, originals, projection),
        )?;
        let (_, (item, _)) = read.value;
        let complete =
            projection.original().collects_evidence() && item.source.source_set_complete();
        Ok(ScopedSourceRead::new(vec![item], Vec::new(), complete))
    }

    fn finish<'source>(
        input: &OriginalCatalogInput<'source, 'source>,
        rows: &mut [Self::Row<'source>],
        coverage: &mut CatalogRecordCoverage,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        item_variant_survey::project(input, rows, cancel)?;
        if let Some(mut mounts) = verified_empty_mounts(input, !rows.is_empty(), cancel)? {
            item::attach_default_mounts(rows, &mut mounts, &input.origins().uses, cancel)?;
        }
        if !input.collects_evidence() {
            return Ok(());
        }
        for row in rows.iter() {
            checkpoint(cancel)?;
            if !row.variant_of().origin().source_set_complete() {
                let index = row
                    .source
                    .source()
                    .record_index()
                    .value()
                    .copied()
                    .ok_or(ExportAccountingError::MissingFieldInspection)?;
                coverage.incomplete_fields.push(index);
            }
        }
        coverage.incomplete_fields.sort_unstable();
        coverage.incomplete_fields.dedup();
        Ok(())
    }
}
