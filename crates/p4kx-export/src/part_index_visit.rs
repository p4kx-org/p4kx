// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, EvidenceMode, RecordTree};

use super::ItemDefinitionSelection;
use super::owner_visit::{EntityScope, EquipmentVisitSummary};
use super::rows::{Family, Projector, ReadOptions};
use super::snapshot;
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_queries::part_index::PartIndexEntry;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::catalog_item_components::item_definition::part_index_read::PartIndexRow;
use crate::record_observation::RecordObservation;

pub(super) struct PartIndex;

impl Projector for PartIndex {
    type Row<'source> = PartIndexRow<'source>;
    const FAMILY: Family = Family::Definitions;

    fn read<'source>(
        _: &'source DataForge<'source>,
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        _: &ReadOptions<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Vec<Self::Row<'source>>>, CatalogError> {
        let read = PartIndexRow::read(tree, projection, admission, cancel)?;
        Ok(read.map(|row| vec![row]))
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits selected Items in physical order, including parts outside factory loadouts.
    /// Coverage includes missing index fields and missing requested name translations.
    ///
    /// # Errors
    /// Returns source, cancellation or visitor errors.
    pub fn visit_part_index<E: From<CatalogError>>(
        &self,
        selection: ItemDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(u32, &PartIndexEntry<'_>) -> Result<(), E>,
    ) -> Result<EquipmentVisitSummary, E> {
        let (records, indices) = selection.parts();
        let mut incomplete = Vec::new();
        let summary = self.visit_equipment_rows::<PartIndex, E>(
            EvidenceMode::Checked,
            records,
            EntityScope::Items(indices),
            cancel,
            |index, owner| {
                owner.validate_inventory(cancel)?;
                let entry = PartIndexEntry::read(&owner.rows, |id| {
                    snapshot::find_public_name(&owner.public_names, id)
                })?;
                if !entry.complete(owner.languages) {
                    incomplete.push(index);
                }
                visit(index, &entry)
            },
        )?;
        Ok(summary.with_incomplete_fields(incomplete))
    }
}

#[cfg(test)]
#[path = "part_index_tests.rs"]
mod tests;
