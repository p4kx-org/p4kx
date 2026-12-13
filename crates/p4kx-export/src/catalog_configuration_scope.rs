// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, RecordTree, StructValue, Value};

use super::super::{
    ConfigurationKind, EntityConfigurationRows, FuelConfigurationKind, ResourceTopologyKind,
};
use super::read_scope;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_facility::{CARGO_GRID_SOURCE_TYPE, FacilityKind};
use crate::catalog_v3::catalog_interactions::{InteractionConfiguration, InteractionKind};
use crate::catalog_v3::catalog_item_alignment::{
    ATTACHABLE, AttachmentTarget, CONTAINER, ItemAlignmentKind, ItemAlignmentRows,
    attachment_target,
};
use crate::catalog_v3::item_alignment_options::AlignmentOptions;
use crate::catalog_v3::item_component_owner::ComponentOwner;
use crate::catalog_v3::{cargo_source, inventory_owner_storage, room_associations};
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::{CatalogError, ExportAccountingError};

#[path = "catalog_configuration_inspection.rs"]
mod inspection;

#[derive(Clone, Copy)]
pub(super) enum Scope {
    All,
    Interactions,
    Ports,
    Attachments,
    PortsAndAttachments,
    Bounds,
    CargoGrids,
    Facilities,
    FacilitiesWithCargoStorage,
    GatewayPanels,
    LoadoutFacilityOwners,
    InventoryConfigurations,
    VehicleArmor,
    ResourceComponents,
    ResourceConnections,
    ResourceTopology(ResourceTopologyKind),
    Fuel(FuelConfigurationKind),
}

pub(super) struct ConfigurationOwner {
    pub(super) configuration: ConfigurationKind,
    pub(super) owner: ComponentOwner,
}

pub(crate) fn read_interactions<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<InteractionConfiguration<'source>>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::Interactions,
    )?;
    Ok(read.map(|rows| rows.interactions))
}

pub(crate) fn read_declared_equipment<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    options: &AlignmentOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<ItemAlignmentRows<'source>>, CatalogError> {
    let read = read_scope(
        tree,
        projection,
        admission,
        options,
        cancel,
        Scope::PortsAndAttachments,
    )?;
    Ok(read.map(|rows| rows.alignment))
}

const fn accepts_topology(declaration: ResourceTopologyKind, kind: ConfigurationKind) -> bool {
    matches!(
        (declaration, kind),
        (
            ResourceTopologyKind::Links,
            ConfigurationKind::Alignment {
                alignment: ItemAlignmentKind::Port,
                ..
            }
        ) | (
            ResourceTopologyKind::VehicleRooms,
            ConfigurationKind::RoomAssociations
        ) | (
            ResourceTopologyKind::ItemRooms,
            ConfigurationKind::ItemRoomAssociation
        )
    )
}

fn panel_selection(
    component: &StructValue<'_>,
    input: &OriginalCatalogInput<'_, '_>,
) -> Option<bool> {
    attachment_selection(component, input, |label| label == "ControlPanel")
}

fn attachment_selection(
    component: &StructValue<'_>,
    input: &OriginalCatalogInput<'_, '_>,
    matches_type: impl FnOnce(&str) -> bool,
) -> Option<bool> {
    if component.type_name() != ATTACHABLE {
        return Some(false);
    }
    match attachment_target(component, input) {
        AttachmentTarget::Other => return Some(false),
        AttachmentTarget::Unknown => return None,
        AttachmentTarget::Definition => {}
    }
    match component.field("AttachDef") {
        Some(Value::Struct(item)) => match item.field("Type") {
            Some(Value::String(label) | Value::Enum(label)) => Some(matches_type(label)),
            None | Some(Value::Null) => Some(false),
            _ => None,
        },
        None | Some(Value::Null) => Some(false),
        _ => None,
    }
}

enum GridDeclaration {
    Explicit,
    Storage(usize),
}

fn grid_declaration(
    components: &[Value<'_>],
    input: &OriginalCatalogInput<'_, '_>,
) -> Option<GridDeclaration> {
    let mut storage = None;
    let mut attachment = None;
    let mut ambiguous = false;
    for (ordinal, slot) in components.iter().enumerate() {
        let Value::Struct(component) = slot else {
            ambiguous |= !matches!(slot, Value::Null);
            continue;
        };
        match component.type_name() {
            CARGO_GRID_SOURCE_TYPE => return Some(GridDeclaration::Explicit),
            inventory_owner_storage::ITEM_COMPONENT => {
                ambiguous |= storage.replace(ordinal).is_some();
            }
            ATTACHABLE => ambiguous |= attachment.replace(component).is_some(),
            _ => {}
        }
    }
    let ordinal = storage?;
    (!ambiguous && attachment_selection(attachment?, input, cargo_source::is_grid)?)
        .then_some(GridDeclaration::Storage(ordinal))
}

impl Scope {
    pub(super) fn configurations(
        self,
        value: &StructValue<'_>,
        input: &OriginalCatalogInput<'_, '_>,
        storage_grid: bool,
    ) -> impl Iterator<Item = ConfigurationKind> {
        // An attachment can independently declare both placement constraints and a panel.
        let panel = self.accepts(ConfigurationKind::Facility(FacilityKind::ControlPanel))
            && matches!(panel_selection(value, input), Some(true));
        self.configuration(value, input)
            .into_iter()
            .chain(panel.then_some(ConfigurationKind::Facility(FacilityKind::ControlPanel)))
            .chain(storage_grid.then_some(ConfigurationKind::Facility(FacilityKind::CargoGrid)))
    }

    fn configuration(
        self,
        value: &StructValue<'_>,
        input: &OriginalCatalogInput<'_, '_>,
    ) -> Option<ConfigurationKind> {
        if matches!(self, Self::Ports) {
            return (value.type_name() == CONTAINER).then_some(ConfigurationKind::Alignment {
                alignment: ItemAlignmentKind::Port,
                occupancy: false,
            });
        }
        if matches!(self, Self::PortsAndAttachments) {
            return ItemAlignmentKind::of(value, input).map(|alignment| {
                ConfigurationKind::Alignment {
                    alignment,
                    occupancy: false,
                }
            });
        }
        if matches!(self, Self::InventoryConfigurations) {
            return match value.type_name() {
                inventory_owner_storage::ITEM_COMPONENT => {
                    Some(ConfigurationKind::InventoryStorage)
                }
                room_associations::VEHICLE => Some(ConfigurationKind::RoomAssociations),
                _ => None,
            };
        }
        if matches!(self, Self::Interactions) {
            return InteractionKind::of(value.type_name()).map(ConfigurationKind::Interaction);
        }
        let kind = ConfigurationKind::of(value, input)?;
        self.accepts(kind).then_some(kind)
    }

    pub(super) fn for_record(
        self,
        tree: &RecordTree<'_>,
        admission: &RecordObservation<'_, '_>,
    ) -> Result<Self, CatalogError> {
        use crate::entity_selection::{self, Selected};
        use crate::scan::CRAFTER_STRUCT;

        if !matches!(self, Self::Facilities | Self::LoadoutFacilityOwners) {
            return Ok(self);
        }
        let Some(Value::Array(components)) = tree.field("Components") else {
            return Ok(self);
        };
        let contains = |name| {
            components.iter().any(
                |slot| matches!(slot, Value::Struct(component) if component.type_name() == name),
            )
        };
        if !contains(crate::catalog_v3::catalog_facility::TRANSPORT_PANEL) {
            return Ok(self);
        }
        let generic = match entity_selection::select(admission.record(), None)
            .map_err(CatalogError::DataForge)?
        {
            Some(Selected::Entity(crate::Kind::Crafters)) => contains(CRAFTER_STRUCT),
            Some(Selected::Entity(_)) => true,
            _ => false,
        };
        Ok(if generic { self } else { Self::GatewayPanels })
    }

    pub(super) fn for_owner(
        self,
        components: &[Value<'_>],
        input: &OriginalCatalogInput<'_, '_>,
    ) -> Option<(Self, Option<usize>)> {
        if !self.accepts(ConfigurationKind::Facility(FacilityKind::CargoGrid)) {
            return Some((self, None));
        }
        let storage = match grid_declaration(components, input) {
            Some(GridDeclaration::Explicit) => None,
            Some(GridDeclaration::Storage(ordinal)) => Some(ordinal),
            None if matches!(self, Self::CargoGrids) => return None,
            None => return Some((self, None)),
        };
        match self {
            Self::Facilities => Some((Self::FacilitiesWithCargoStorage, storage)),
            _ => Some((self, storage)),
        }
    }

    fn accepts(self, kind: ConfigurationKind) -> bool {
        match self {
            // Gateway owners also occur outside the generic entity families.
            Self::All => !matches!(
                kind,
                ConfigurationKind::Facility(FacilityKind::TransportGatewayControlPanel)
            ),
            Self::GatewayPanels => matches!(
                kind,
                ConfigurationKind::Facility(FacilityKind::TransportGatewayControlPanel)
            ),
            Self::Attachments => matches!(
                kind,
                ConfigurationKind::Alignment {
                    alignment: ItemAlignmentKind::Attachment,
                    ..
                }
            ),
            Self::Bounds => matches!(
                kind,
                ConfigurationKind::Alignment {
                    occupancy: true,
                    ..
                } | ConfigurationKind::RoomAssociations
                    | ConfigurationKind::ObjectMetadataBounds
            ),
            Self::CargoGrids => matches!(
                kind,
                ConfigurationKind::Facility(FacilityKind::CargoGrid)
                    | ConfigurationKind::InventoryStorage
            ),
            Self::Facilities => matches!(kind, ConfigurationKind::Facility(_)),
            Self::FacilitiesWithCargoStorage => matches!(
                kind,
                ConfigurationKind::Facility(_) | ConfigurationKind::InventoryStorage
            ),
            Self::LoadoutFacilityOwners => matches!(
                kind,
                ConfigurationKind::Facility(_)
                    | ConfigurationKind::InventoryStorage
                    | ConfigurationKind::RoomAssociations
            ),
            Self::VehicleArmor => matches!(kind, ConfigurationKind::VehicleArmor),
            Self::ResourceComponents => matches!(kind, ConfigurationKind::Resource),
            Self::ResourceConnections => matches!(kind, ConfigurationKind::Connection(_)),
            Self::ResourceTopology(declaration) => accepts_topology(declaration, kind),
            Self::Fuel(requested) => {
                matches!(kind, ConfigurationKind::Fuel(actual) if actual == requested)
            }
            Self::Interactions
            | Self::Ports
            | Self::PortsAndAttachments
            | Self::InventoryConfigurations => false,
        }
    }

    pub(super) fn project<'source>(
        self,
        rows: &mut EntityConfigurationRows<'source>,
        selected: ConfigurationOwner,
        source: Observed<'_, '_, '_, 'source>,
        options: &AlignmentOptions<'_>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<(), CatalogError> {
        let ConfigurationOwner {
            configuration,
            owner,
        } = selected;
        match self {
            Self::LoadoutFacilityOwners
                if matches!(configuration, ConfigurationKind::RoomAssociations) =>
            {
                rows.inventory.vehicle_storage(&owner, source, notes)
            }
            Self::All
            | Self::Interactions
            | Self::CargoGrids
            | Self::Facilities
            | Self::FacilitiesWithCargoStorage
            | Self::GatewayPanels
            | Self::LoadoutFacilityOwners
            | Self::VehicleArmor
            | Self::ResourceComponents
            | Self::ResourceConnections
            | Self::Fuel(_) => {
                rows.push_configuration(configuration, owner, source, options, projection, notes)
            }
            Self::ResourceTopology(declaration) => {
                rows.topology.project(declaration, owner, source, notes)
            }
            Self::Ports | Self::Attachments | Self::PortsAndAttachments => {
                let ConfigurationKind::Alignment { alignment, .. } = configuration else {
                    return Err(ExportAccountingError::ConflictingSourceDatum.into());
                };
                rows.alignment
                    .push(alignment, owner, source, options, projection, notes)
            }
            Self::InventoryConfigurations => match configuration {
                ConfigurationKind::InventoryStorage => rows.inventory.storage(owner, source, notes),
                ConfigurationKind::RoomAssociations => {
                    rows.inventory.vehicle_storage(&owner, source, notes)
                }
                _ => Err(ExportAccountingError::ConflictingSourceDatum.into()),
            },
            Self::Bounds => match configuration {
                ConfigurationKind::Alignment {
                    occupancy: true, ..
                } => rows.inventory.occupancy(owner, source, notes),
                ConfigurationKind::RoomAssociations => {
                    rows.inventory.vehicle_bounds(&owner, source, notes)
                }
                ConfigurationKind::ObjectMetadataBounds => {
                    rows.inventory.metadata(owner, source, notes)
                }
                _ => Err(ExportAccountingError::ConflictingSourceDatum.into()),
            },
        }
    }
}
