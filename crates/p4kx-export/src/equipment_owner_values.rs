// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};

use super::super::declared::{Declarations, OWNER_KINDS};
use super::super::interactions::{InteractionConfiguration, Interactions};
use super::super::item_port_visit::ItemPorts;
use super::super::rows::{Attachments, Bounds, Definitions, Projector};
use super::super::{
    DeclaredEquipment, EquipmentValues, InventoryOwnerBounds, ItemAttachmentComponent,
    ItemDefinition, ItemDefinitionSelection,
};
use super::{EntityScope, EquipmentVisitSummary};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ItemPortContainer, ValueSelection, ValuesOnly,
};
use crate::catalog_v3::catalog_interactions::SOURCE_TYPES;

/// Physical selection and counts for a values-only equipment visit.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[must_use]
#[non_exhaustive]
pub struct EquipmentValueSummary {
    /// Availability of the authored family.
    pub availability: DatasetAvailability,
    /// Number of readable candidates delivered, including empty snapshots.
    pub owner_count: usize,
    /// Number of rows delivered across all owners.
    pub row_count: usize,
    /// Missing physical indices for a `RecordIndices` batch, empty for other selections.
    pub missing_record_indices: Vec<u32>,
    /// Failures encountered while selecting records.
    pub selection: ValueSelection,
    /// Field origins and dependency coverage were not assessed.
    pub evidence: EvidenceStatus,
}

impl EquipmentValueSummary {
    fn from_visit(summary: EquipmentVisitSummary) -> Self {
        Self {
            availability: summary.availability,
            owner_count: summary.owner_count,
            row_count: summary.row_count,
            missing_record_indices: summary.missing_record_indices,
            selection: ValueSelection::physical(summary.coverage),
            evidence: EvidenceStatus::Unassessed,
        }
    }
}

macro_rules! owner_visitor {
    ($name:ident, $projector:ty, $row:ident, $scope:expr, $description:literal) => {
        #[doc = concat!("Visits ", $description, " in physical order without optional evidence.")]
        ///
        /// # Errors
        /// Returns input, cancellation or visitor errors.
        pub fn $name<E: From<CatalogError>>(
            &self,
            selection: CatalogRecordSelection,
            cancel: Option<&CancelToken>,
            visit: impl for<'source> FnMut(
                u32,
                &EquipmentValues<'source, $row<'source>>,
            ) -> Result<(), E>,
        ) -> Result<EquipmentValueSummary, E> {
            self.visit_equipment_values::<$projector, E>(selection, $scope, cancel, visit)
        }
    };
}

impl ValuesOnly<'_, '_> {
    owner_visitor!(
        visit_item_bounds,
        Bounds,
        InventoryOwnerBounds,
        EntityScope::All,
        "item bounds"
    );
    owner_visitor!(
        visit_attachment_constraints,
        Attachments,
        ItemAttachmentComponent,
        EntityScope::All,
        "attachment constraints"
    );
    owner_visitor!(
        visit_item_ports,
        ItemPorts,
        ItemPortContainer,
        EntityScope::All,
        "item ports"
    );
    owner_visitor!(
        visit_interactions,
        Interactions,
        InteractionConfiguration,
        EntityScope::Components(SOURCE_TYPES),
        "interaction components"
    );

    /// Visits selected Item definitions in physical order, including empty snapshots.
    ///
    /// # Errors
    /// Returns input, cancellation or visitor errors.
    pub fn visit_item_definitions<E: From<CatalogError>>(
        &self,
        selection: ItemDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
        visit: impl for<'source> FnMut(
            u32,
            &EquipmentValues<'source, ItemDefinition<'source>>,
        ) -> Result<(), E>,
    ) -> Result<EquipmentValueSummary, E> {
        let (records, indices) = selection.parts();
        self.visit_equipment_values::<Definitions, E>(
            records,
            EntityScope::Items(indices),
            cancel,
            visit,
        )
    }

    /// Visits physical owners and their declared ports and attachments.
    ///
    /// # Errors
    /// Returns input, cancellation or visitor errors.
    pub fn visit_declared_equipment<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        mut visit: impl for<'source> FnMut(
            &EquipmentValues<'source, DeclaredEquipment<'source>>,
        ) -> Result<(), E>,
    ) -> Result<EquipmentValueSummary, E> {
        self.visit_equipment_values::<Declarations, E>(
            selection,
            EntityScope::Kinds(OWNER_KINDS),
            cancel,
            |_, values| visit(values),
        )
    }

    pub(in super::super) fn visit_equipment_values<P: Projector, E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        scope: EntityScope<'_>,
        cancel: Option<&CancelToken>,
        mut visit: impl for<'source> FnMut(
            u32,
            &EquipmentValues<'source, P::Row<'source>>,
        ) -> Result<(), E>,
    ) -> Result<EquipmentValueSummary, E> {
        self.parsed
            .visit_equipment_rows::<P, E>(
                EvidenceMode::ValuesOnly,
                selection,
                scope,
                cancel,
                |index, owner| {
                    let archive = owner.archive;
                    let values = owner
                        .into_batch()
                        .values(archive, cancel, convert::identity)?;
                    visit(index, &values)
                },
            )
            .map(EquipmentValueSummary::from_visit)
    }
}
