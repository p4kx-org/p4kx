// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Guid, SourceUseRole, SourceValue, Value};

use super::PortDefinitionLink;
use crate::catalog_read::CatalogRecordContext;
use crate::catalog_read::original::{OriginalValueEdge, OriginalValueFact, OriginalValuePart};
use crate::catalog_v3::item_component_owner::ComponentOwnerCoordinate;
use crate::{CatalogError, ExportAccountingError};

#[derive(Clone, Copy)]
pub(crate) struct PortOwnerCoordinate {
    component: ComponentOwnerCoordinate,
    event_ordinal: u64,
    port_ordinal: u32,
}

impl PortOwnerCoordinate {
    pub(crate) fn from_fact(
        component: ComponentOwnerCoordinate,
        port: &OriginalValueFact<'_, '_, '_>,
    ) -> Result<Self, CatalogError> {
        let OriginalValueEdge::Element { ordinal } = port.edge() else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        if !matches!(port.value(), Value::Struct(value) if value.type_name() == super::PORT) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(Self {
            component,
            event_ordinal: port.location_ordinal(OriginalValuePart::Value),
            port_ordinal: u32::try_from(ordinal)
                .map_err(|_| ExportAccountingError::CounterOverflow)?,
        })
    }

    pub(crate) const fn key(&self) -> (u32, u32) {
        (self.component.ordinal(), self.port_ordinal)
    }

    pub(crate) fn bind(
        &self,
        context: &CatalogRecordContext<'_>,
        guid: Guid,
    ) -> Result<PortDefinitionLink, CatalogError> {
        let owner = self.component.bind(context, guid)?;
        let port_ordinal = context.sources().value_at(
            context.dataforge(),
            OriginalValuePart::Value.location(self.component.record_index(), self.event_ordinal),
            SourceUseRole::Conversion,
            SourceValue::Present(self.port_ordinal),
            true,
        )?;
        Ok(PortDefinitionLink::Projected {
            owner,
            port_ordinal,
        })
    }
}
