// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::super::EntityConfigurationRows;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueEdge, OriginalValueFact};
use crate::catalog_v3::catalog_item_alignment::PortOwnerCoordinate;
use crate::catalog_v3::item_component_owner::ComponentOwnerCoordinate;
use crate::{CatalogError, ExportAccountingError};

pub(super) enum OwnerCoordinates<'read> {
    Attachments(&'read mut Vec<ComponentOwnerCoordinate>),
    Ports(&'read mut Vec<PortOwnerCoordinate>),
}

impl OwnerCoordinates<'_> {
    pub(super) fn capture<'scope, 'read, 'source>(
        &mut self,
        record: u32,
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        component: &OriginalValueFact<'scope, 'read, 'source>,
        rows: &EntityConfigurationRows<'source>,
    ) -> Result<(), CatalogError> {
        let owner = ComponentOwnerCoordinate::from_fact(record, component)?;
        match self {
            Self::Attachments(coordinates) => coordinates.push(owner),
            Self::Ports(coordinates) => {
                capture_ports(coordinates, owner, originals, component, rows)?;
            }
        }
        Ok(())
    }
}

fn capture_ports<'scope, 'read, 'source>(
    coordinates: &mut Vec<PortOwnerCoordinate>,
    owner: ComponentOwnerCoordinate,
    originals: &OriginalFlowFields<'scope, 'read, 'source>,
    component: &OriginalValueFact<'scope, 'read, 'source>,
    rows: &EntityConfigurationRows<'source>,
) -> Result<(), CatalogError> {
    let row = rows
        .alignment
        .port_containers()
        .last()
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    if row.owner_record_index().value() != Some(&owner.record_index())
        || row.component_ordinal().value() != Some(&owner.ordinal())
    {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let Some(ports) = row.ports().value() else {
        return Ok(());
    };
    let (_, field) = originals
        .field(Some(component), "Ports")?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    for (index, port) in ports.iter().enumerate() {
        originals.check_cancel()?;
        let Some(port) = port.value() else {
            continue;
        };
        let fact = originals.child(
            Some(field.ordinal()),
            OriginalValueEdge::Element {
                ordinal: u64::try_from(index)
                    .map_err(|_| ExportAccountingError::CounterOverflow)?,
            },
        )?;
        let coordinate = PortOwnerCoordinate::from_fact(owner, fact)?;
        if port.port_ordinal().value() != Some(&coordinate.key().1) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        coordinates.push(coordinate);
    }
    Ok(())
}
