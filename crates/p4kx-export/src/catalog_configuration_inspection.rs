// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_extraction::{CancelToken, RecordTree, StructValue, Value};

use super::{ConfigurationKind, FuelConfigurationKind, Scope, panel_selection};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact};
use crate::catalog_v3::catalog_facility::FacilityKind;
use crate::catalog_v3::catalog_item_alignment::{ATTACHABLE, AttachmentTarget, attachment_target};
use crate::export_field_inspection::ConfigurationInspection;

impl Scope {
    pub(in super::super) const fn inspection(self) -> Option<ConfigurationInspection> {
        match self {
            Self::GatewayPanels => Some(ConfigurationInspection::TransportGatewayPanel),
            Self::VehicleArmor => Some(ConfigurationInspection::VehicleArmor),
            Self::ResourceComponents => Some(ConfigurationInspection::ResourceComponent),
            Self::ResourceConnections => Some(ConfigurationInspection::ResourceConnection),
            Self::ResourceTopology(declaration) => Some(declaration.inspection()),
            Self::Fuel(FuelConfigurationKind::Tank) => Some(ConfigurationInspection::FuelTank),
            Self::Fuel(FuelConfigurationKind::Intake) => Some(ConfigurationInspection::FuelIntake),
            Self::Fuel(FuelConfigurationKind::Container) => {
                Some(ConfigurationInspection::ResourceContainer)
            }
            _ => None,
        }
    }

    pub(in super::super) const fn inspected_members(self) -> Option<&'static [&'static str]> {
        match self {
            Self::ResourceTopology(declaration) => declaration.inspected_members(),
            _ => None,
        }
    }

    pub(in super::super) fn visit_inspection_spans<'scope, 'read, 'source>(
        self,
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        component: &OriginalValueFact<'scope, 'read, 'source>,
        mut visit: impl FnMut(Range<usize>) -> Result<(), CatalogError>,
    ) -> Result<(), CatalogError> {
        if let Some(members) = self.inspected_members() {
            for name in members {
                if let Some((_, field)) = originals.field(Some(component), name)? {
                    visit(originals.span(field)?)?;
                }
            }
        } else {
            visit(originals.span(component)?)?;
        }
        Ok(())
    }

    pub(in super::super) fn selection_complete(
        self,
        tree: &RecordTree<'_>,
        input: &OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
    ) -> Result<bool, CatalogError> {
        if matches!(self, Self::All) {
            return Ok(false);
        }
        let Some(value) = tree.field("Components") else {
            return Ok(true);
        };
        let Value::Array(components) = value else {
            return Ok(matches!(value, Value::Null));
        };
        for value in components {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            let complete = match value {
                Value::Error(_) => false,
                Value::Struct(component)
                    if matches!(
                        self,
                        Self::Attachments | Self::PortsAndAttachments | Self::Bounds
                    ) && component.type_name() == ATTACHABLE =>
                {
                    self.attachment_complete(component, input)
                }
                Value::Struct(component)
                    if self.accepts(ConfigurationKind::Facility(FacilityKind::ControlPanel)) =>
                {
                    panel_selection(component, input).is_some()
                }
                Value::Struct(_) | Value::Null => true,
                _ => !matches!(
                    self,
                    Self::CargoGrids
                        | Self::Facilities
                        | Self::GatewayPanels
                        | Self::FacilitiesWithCargoStorage
                        | Self::LoadoutFacilityOwners
                        | Self::InventoryConfigurations
                ),
            };
            if !complete {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn attachment_complete(
        self,
        component: &StructValue<'_>,
        input: &OriginalCatalogInput<'_, '_>,
    ) -> bool {
        if matches!(self, Self::Bounds) && matches!(component.field("AttachDef"), Some(Value::Null))
        {
            return true;
        }
        match attachment_target(component, input) {
            AttachmentTarget::Unknown => false,
            AttachmentTarget::Definition if matches!(self, Self::Bounds) => {
                !matches!(component.field("AttachDef"), Some(Value::Error(_)))
            }
            _ => true,
        }
    }
}
