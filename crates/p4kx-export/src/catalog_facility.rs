// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceUses, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::authored_fields::{AuthoredRestriction, Observed};
use super::catalog_item_alignment::{ATTACHABLE, DEFINITION};
use super::catalog_seat::{self, Seat};
use super::inventory_container_definition::InventoryContainerDefinition;
use super::inventory_owner_storage::ITEM_COMPONENT;
use super::item_component_owner::ComponentOwner;
use super::medical::med_bed::{self, MedBed};
use super::medical::med_bed_surgery_names::MedBedSurgeryNames;
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::scan::CRAFTER_STRUCT;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;

#[path = "facility_cargo_capacity.rs"]
mod capacity;
pub use capacity::{CapacityStatus, CargoGridCapacity};
pub(super) use capacity::{
    OwnerComponents, project as project_cargo_capacity, target_for_owner as cargo_target_for_owner,
};
pub use cargo_grid::CargoGrid;
#[path = "facility_cargo_grid.rs"]
mod cargo_grid;
#[path = "facility_logout.rs"]
mod logout;
#[path = "facility_outfit_hanger.rs"]
mod outfit_hanger;

pub(crate) const CARGO_GRID_SOURCE_TYPE: &str = cargo_grid::COMPONENT;
pub(crate) const CARGO_GRID_CANDIDATES: &[&str] = &[CARGO_GRID_SOURCE_TYPE, ITEM_COMPONENT];

pub(crate) const TRANSPORT_PANEL: &str = "TransportGatewayControlPanelParams";

pub(crate) struct GatewayProbe<'source>(Option<p4kx_extraction::PointerProbe<'source>>);

impl<'source> GatewayProbe<'source> {
    pub(crate) fn new(forge: &'source p4kx_extraction::DataForge<'source>) -> Self {
        Self(forge.pointer_probe("Components", TRANSPORT_PANEL))
    }

    pub(crate) fn matches(
        &self,
        record: &p4kx_extraction::Record<'source>,
        trees: &mut p4kx_extraction::TreeBuilder<'source>,
    ) -> Result<bool, p4kx_extraction::DataForgeError> {
        let Some(probe) = &self.0 else {
            return Ok(false);
        };
        Ok(record.type_name()? == p4kx_assembly::ENTITY_TYPE && trees.holds(probe, record)?)
    }
}

// Storage and attachment components need value checks before they establish facilities.
pub(crate) fn declares_facility(name: &str) -> bool {
    FacilityKind::of(name).is_some()
}

pub(crate) const LOCALIZED_TYPES: &[&str] = &[med_bed::COMPONENT];

pub(crate) const CANDIDATE_TYPES: &[&str] = &[
    catalog_seat::COMPONENT,
    med_bed::COMPONENT,
    cargo_grid::COMPONENT,
    logout::COMPONENT,
    outfit_hanger::COMPONENT,
    CRAFTER_STRUCT,
    TRANSPORT_PANEL,
    ATTACHABLE,
];

/// The authored family of a facility component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::schema_vocabulary::open_string_vocabulary)]
#[non_exhaustive]
pub enum FacilityKind {
    /// A seat and its controls.
    Seat,
    /// A medical bed and its authored services.
    MedBed,
    /// A Cargo Grid and its capacity operands.
    CargoGrid,
    /// An authored logout or respawn interaction.
    Logout,
    /// An outfit hanger and its interaction settings.
    OutfitHanger,
    /// A fabrication component, independently of its available recipes.
    Crafter,
    /// An attachment explicitly classified as a control panel.
    ControlPanel,
    /// A transport gateway control component.
    TransportGatewayControlPanel,
}

impl FacilityKind {
    pub(super) fn of(source_type: &str) -> Option<Self> {
        match source_type {
            catalog_seat::COMPONENT => Some(Self::Seat),
            med_bed::COMPONENT => Some(Self::MedBed),
            cargo_grid::COMPONENT => Some(Self::CargoGrid),
            logout::COMPONENT => Some(Self::Logout),
            outfit_hanger::COMPONENT => Some(Self::OutfitHanger),
            CRAFTER_STRUCT => Some(Self::Crafter),
            TRANSPORT_PANEL => Some(Self::TransportGatewayControlPanel),
            _ => None,
        }
    }
}

/// The configuration of one original facility component.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct Facility<'source> {
    #[serde(flatten)]
    owner: ComponentOwner,
    source_type: SourcedValue<&'source str>,
    #[serde(flatten)]
    fields: FacilityFields<'source>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum FacilityFields<'source> {
    Seat(Box<Seat<'source>>),
    MedBed(Box<MedBed<'source>>),
    CargoGrid(Box<CargoGrid<'source>>),
    Logout(Box<logout::Logout<'source>>),
    OutfitHanger(Box<outfit_hanger::OutfitHanger<'source>>),
    Crafter {},
    ControlPanel {
        definition: Box<SourcedValue<PanelDefinition<'source>>>,
    },
    TransportGatewayControlPanel {},
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
struct PanelDefinition<'source> {
    item_type: SourcedValue<AuthoredRestriction<'source, &'source str>>,
}

impl<'source> Facility<'source> {
    pub(super) const fn cargo_grid(&self) -> bool {
        matches!(self.kind(), FacilityKind::CargoGrid)
    }

    /// Returns the exact authored facility family.
    #[must_use]
    pub const fn kind(&self) -> FacilityKind {
        match self.fields {
            FacilityFields::Seat(_) => FacilityKind::Seat,
            FacilityFields::MedBed(_) => FacilityKind::MedBed,
            FacilityFields::CargoGrid(_) => FacilityKind::CargoGrid,
            FacilityFields::Logout(_) => FacilityKind::Logout,
            FacilityFields::OutfitHanger(_) => FacilityKind::OutfitHanger,
            FacilityFields::Crafter {} => FacilityKind::Crafter,
            FacilityFields::ControlPanel { .. } => FacilityKind::ControlPanel,
            FacilityFields::TransportGatewayControlPanel {} => {
                FacilityKind::TransportGatewayControlPanel
            }
        }
    }

    /// Borrows the sourced kind declaration of this facility.
    #[must_use]
    pub const fn source_type(&self) -> &SourcedValue<&'source str> {
        &self.source_type
    }

    /// Borrows the original surgery name field for a Medical Bed, including its read state.
    #[must_use]
    pub fn surgery_names(&self) -> Option<&SourcedValue<MedBedSurgeryNames<'source>>> {
        match &self.fields {
            FacilityFields::MedBed(bed) => Some(bed.surgery_names()),
            _ => None,
        }
    }

    /// Borrows the authored Cargo Grid configuration when this facility represents a Grid.
    #[must_use]
    pub fn cargo_grid_fields(&self) -> Option<&CargoGrid<'source>> {
        match &self.fields {
            FacilityFields::CargoGrid(grid) => Some(grid),
            _ => None,
        }
    }

    pub(super) fn set_cargo_capacity(
        &mut self,
        capacity: CargoGridCapacity,
        definition: Option<&InventoryContainerDefinition<'_>>,
        sources: &SourceUses,
    ) -> Result<(), CatalogError> {
        let FacilityFields::CargoGrid(grid) = &mut self.fields else {
            return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
        };
        if self.source_type.value() == Some(&ITEM_COMPONENT)
            && let Some(definition) = definition
        {
            grid.classify_open_storage(definition, &capacity, sources)?;
        }
        grid.capacity = Some(capacity);
        Ok(())
    }

    pub(super) fn gateway(
        owner: ComponentOwner,
        source: Observed<'_, '_, '_, 'source>,
        _notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            owner,
            source_type: source.source_type_value()?,
            fields: FacilityFields::TransportGatewayControlPanel {},
        })
    }

    pub(super) fn read(
        kind: FacilityKind,
        owner: ComponentOwner,
        source: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let fields = match kind {
            FacilityKind::Crafter => FacilityFields::Crafter {},
            FacilityKind::TransportGatewayControlPanel => {
                return Self::gateway(owner, source, notes);
            }
            FacilityKind::ControlPanel => FacilityFields::ControlPanel {
                definition: Box::new(source.owned(
                    "AttachDef",
                    &[DEFINITION],
                    notes,
                    |item, notes| {
                        Ok(PanelDefinition {
                            item_type: item.restriction_label("Type", notes)?,
                        })
                    },
                )?),
            },
            FacilityKind::Seat => FacilityFields::Seat(Box::new(Seat::read(source, notes)?)),
            FacilityKind::MedBed => {
                FacilityFields::MedBed(Box::new(MedBed::read(source, projection, notes)?))
            }
            FacilityKind::Logout => {
                FacilityFields::Logout(Box::new(logout::Logout::read(source, notes)?))
            }
            FacilityKind::OutfitHanger => FacilityFields::OutfitHanger(Box::new(
                outfit_hanger::OutfitHanger::read(source, notes)?,
            )),
            FacilityKind::CargoGrid => {
                FacilityFields::CargoGrid(Box::new(CargoGrid::read(source, notes)?))
            }
        };
        Ok(Self {
            owner,
            source_type: source.source_type_value()?,
            fields,
        })
    }

    /// Borrows the original physical owner and component coordinates.
    #[must_use]
    pub const fn owner(&self) -> &ComponentOwner {
        &self.owner
    }
}
