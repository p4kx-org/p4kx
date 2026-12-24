// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, RecordTree};

use super::{
    EntityConfigurationRows, FuelConfigurationKind, FuelIntake, FuelTank, ResourceComponent,
    ResourceConnection, ResourceContainer, ResourceTopologyKind, VehicleArmor,
};
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::catalog_item_alignment::{ItemAttachmentComponent, ItemPortContainer};
use crate::catalog_v3::inventory_owner_bounds::InventoryOwnerBounds;
use crate::catalog_v3::inventory_owner_storage::InventoryOwnerStorage;
use crate::catalog_v3::item_alignment_options::AlignmentOptions;
use crate::catalog_v3::resource_topology_declarations::ResourceTopologyDeclarations;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<(EntityConfigurationRows<'source>, Vec<FieldError>), CatalogError> {
    let read = read_scope(tree, projection, admission, options, cancel, Scope::All)?;
    Ok((read.value, read.notes))
}

pub(crate) fn read_item_ports<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<(Vec<ItemPortContainer<'source>>, Vec<FieldError>), CatalogError> {
    let read = read_item_ports_scoped(tree, projection, admission, options, cancel)?;
    Ok((read.value, read.notes))
}

pub(crate) fn read_item_ports_scoped<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<ItemPortContainer<'source>>>, CatalogError> {
    let read = read_scope(tree, projection, admission, options, cancel, Scope::Ports)?;
    Ok(read.map(|rows| rows.alignment.into_port_containers()))
}

#[path = "catalog_configuration_scope.rs"]
mod scope;
use self::projection::read_scope;
pub(crate) use self::projection::{
    read_attachment_owner_coordinates, read_port_owner_coordinates, unreadable_components,
};
use self::scope::Scope;

#[path = "catalog_configuration_projection.rs"]
mod projection;
pub(crate) use self::scope::{read_declared_equipment, read_interactions};

pub(crate) fn read_attachment_constraints<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<ItemAttachmentComponent<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::Attachments,
    )?;
    Ok(read.map(|rows| rows.alignment.into_attachment_components()))
}

pub(crate) fn read_item_bounds<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<InventoryOwnerBounds<'source>>>, CatalogError> {
    let read = read_scope(tree, projection, admission, options, cancel, Scope::Bounds)?;
    Ok(read.map(|rows| rows.inventory.into_bounds()))
}

pub(crate) fn read_inventory_configurations<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<InventoryOwnerStorage<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::InventoryConfigurations,
    )?;
    Ok(read.map(|rows| rows.inventory.into_storage()))
}

pub(crate) fn read_loadout_facility_owners<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<EntityConfigurationRows<'source>>, CatalogError> {
    read_scope(
        tree,
        projection,
        admission,
        &AlignmentOptions::default(),
        cancel,
        Scope::LoadoutFacilityOwners,
    )
}

#[derive(Clone, Copy)]
pub(crate) enum FacilitySelection {
    CargoGrids,
    All,
}

pub(crate) fn read_facility_configurations<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    selection: FacilitySelection,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<EntityConfigurationRows<'source>>, CatalogError> {
    let scope = match selection {
        FacilitySelection::CargoGrids => Scope::CargoGrids,
        FacilitySelection::All => Scope::Facilities,
    };
    read_scope(tree, projection, admission, options, cancel, scope)
}

pub(crate) fn read_vehicle_armor<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<VehicleArmor<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::VehicleArmor,
    )?;
    Ok(read.map(|rows| rows.vehicle_armor))
}

pub(crate) fn read_resource_connections<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<ResourceConnection<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::ResourceConnections,
    )?;
    Ok(read.map(|rows| rows.connections))
}

pub(crate) fn read_resource_components<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<ResourceComponent<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::ResourceComponents,
    )?;
    Ok(read.map(|rows| rows.resources))
}

pub(crate) fn read_resource_containers<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<ResourceContainer<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::Fuel(FuelConfigurationKind::Container),
    )?;
    Ok(read.map(|rows| rows.fuel.containers))
}

pub(crate) fn read_fuel_intakes<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<FuelIntake<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::Fuel(FuelConfigurationKind::Intake),
    )?;
    Ok(read.map(|rows| rows.fuel.intakes))
}

pub(crate) fn read_fuel_tanks<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<FuelTank<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::Fuel(FuelConfigurationKind::Tank),
    )?;
    Ok(read.map(|rows| rows.fuel.tanks))
}

pub(crate) fn read_resource_topology<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    declaration: ResourceTopologyKind,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<ResourceTopologyDeclarations<'source>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        &AlignmentOptions::default(),
        cancel,
        Scope::ResourceTopology(declaration),
    )?;
    Ok(read.map(|rows| rows.topology))
}
