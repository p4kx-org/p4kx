// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::CancelToken;

use super::rows::{self, Projector};
use super::{
    EquipmentSnapshot, EquipmentValues, Facility, InventoryContainerDefinition,
    InventoryOwnerStorage, batch, record_query,
};
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordSelection, ValueSelection, ValuesOnly};

pub use super::cargo_read::FacilityOwner;
pub use crate::catalog_v3::catalog_facility::FacilityKind;
pub use crate::catalog_v3::medical::med_bed_surgery_names::{
    MedBedInjuryNames, MedBedSurgeryNames,
};

/// Selected facilities, injury labels and reached cargo-capacity evidence.
pub type FacilitySnapshot<'source> = EquipmentSnapshot<'source, FacilityOwner<'source>>;

record_query::unlocalized!(@functions rows::Facilities, FacilitySnapshot, with_facilities, with_facilities_from);

/// Facilities and reached storage inputs without an assessment of dependency coverage.
#[derive(Debug)]
#[non_exhaustive]
pub struct FacilityValueOwner<'source> {
    /// Facilities in original component order.
    pub facilities: Vec<Facility<'source>>,
    /// Co-owned storage configurations consulted for capacity.
    pub inventory_configurations: Vec<InventoryOwnerStorage<'source>>,
    /// Inventory definition admitted to capacity calculation, when readable.
    pub inventory_container: Option<InventoryContainerDefinition<'source>>,
    /// Physical selection failures for the inventory definition.
    pub inventory_selection: ValueSelection,
}

impl<'source> From<FacilityOwner<'source>> for FacilityValueOwner<'source> {
    fn from(owner: FacilityOwner<'source>) -> Self {
        Self {
            facilities: owner.facilities,
            inventory_configurations: owner.inventory_configurations,
            inventory_container: owner.inventory_container,
            inventory_selection: ValueSelection::physical(owner.dependency_coverage),
        }
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies facilities, selected injury labels and cargo capacities without a dependency audit.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_facilities<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(EquipmentValues<'_, FacilityValueOwner<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.facility_values::<rows::Facilities, T>(selection, cancel, inspect)
    }

    /// Supplies one physical owner's cargo grid values without a dependency audit.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_cargo_grids<T>(
        &self,
        record_index: u32,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(EquipmentValues<'_, FacilityValueOwner<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.facility_values::<rows::CargoGrids, T>(
            CatalogRecordSelection::RecordIndex(record_index),
            cancel,
            inspect,
        )
    }

    fn facility_values<P, T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(EquipmentValues<'_, FacilityValueOwner<'_>>) -> T,
    ) -> Result<T, CatalogError>
    where
        P: for<'source> Projector<Row<'source> = FacilityOwner<'source>>,
    {
        batch::project::<P, T>(self, selection, cancel, |batch, archive| {
            let values = batch.values(archive, cancel, |rows| {
                rows.into_iter().map(FacilityValueOwner::from).collect()
            })?;
            Ok(inspect(values))
        })
    }
}
