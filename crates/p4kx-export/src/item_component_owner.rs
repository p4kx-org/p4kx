// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Guid, RecordTree, SourceUseRole, SourceValue, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use crate::catalog_read::CatalogRecordContext;
use crate::catalog_read::original::{
    OriginalFlowFields, OriginalValueEdge, OriginalValueFact, OriginalValuePart,
};
use crate::guid_text::CatalogGuid;
use crate::record_header_field::RecordHeaderField;
use crate::schema_fields::every_field_required;
use crate::{CatalogError, ExportAccountingError};

/// The shared physical Record and original Components slot of a configuration.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ComponentOwner {
    owner_guid: SourcedValue<CatalogGuid>,
    owner_record_index: SourcedValue<u32>,
    component_ordinal: SourcedValue<u32>,
}

impl ComponentOwner {
    #[cfg(test)]
    pub(super) fn fixture(
        sources: &p4kx_extraction::SourceUses,
        record: u32,
        component: u32,
    ) -> Self {
        Self {
            owner_guid: sources.value(SourceValue::Absent, &[], true),
            owner_record_index: sources.value(SourceValue::Present(record), &[], true),
            component_ordinal: sources.value(SourceValue::Present(component), &[], true),
        }
    }

    pub(super) fn read<'scope, 'read, 'source>(
        tree: &RecordTree<'source>,
        context: &CatalogRecordContext<'_>,
        original: &OriginalFlowFields<'scope, 'read, 'source>,
        component: &OriginalValueFact<'scope, 'read, 'source>,
    ) -> Result<Self, CatalogError> {
        Self::with_ordinal(context, tree.guid(), tree.record_index(), || {
            Self::ordinal(original, component)
        })
    }

    fn with_ordinal(
        context: &CatalogRecordContext<'_>,
        guid: Guid,
        record_index: u32,
        bind_ordinal: impl FnOnce() -> Result<SourcedValue<u32>, CatalogError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            owner_guid: context.header_value(
                RecordHeaderField::Guid,
                SourceValue::Present(CatalogGuid(guid)),
            )?,
            owner_record_index: context.header_selector(
                RecordHeaderField::RecordIndex,
                SourceValue::Present(record_index),
            )?,
            component_ordinal: bind_ordinal()?,
        })
    }

    pub(super) fn ordinal<'scope, 'read, 'source>(
        original: &OriginalFlowFields<'scope, 'read, 'source>,
        component: &OriginalValueFact<'scope, 'read, 'source>,
    ) -> Result<SourcedValue<u32>, CatalogError> {
        original.span(component)?;
        let ordinal = component_ordinal(component)?;
        Ok(component
            .bind(
                OriginalValuePart::Value,
                SourceValue::Present(ordinal),
                SourceUseRole::Conversion,
                true,
            )?
            .into_cell(original.sources()))
    }

    /// Borrows the original owner GUID.
    #[must_use]
    pub const fn guid(&self) -> &SourcedValue<CatalogGuid> {
        &self.owner_guid
    }

    /// Borrows the original Components array position.
    #[must_use]
    pub const fn component_ordinal(&self) -> &SourcedValue<u32> {
        &self.component_ordinal
    }

    /// Borrows the physical owner Record position.
    #[must_use]
    pub const fn record_index(&self) -> &SourcedValue<u32> {
        &self.owner_record_index
    }

    pub(super) const fn key(&self) -> (Option<u32>, Option<u32>) {
        (
            self.owner_record_index.value().copied(),
            self.component_ordinal.value().copied(),
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ComponentOwnerCoordinate {
    event_ordinal: u64,
    ordinal: u32,
    record_index: u32,
}

impl ComponentOwnerCoordinate {
    pub(super) fn from_fact(
        record_index: u32,
        component: &OriginalValueFact<'_, '_, '_>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            ordinal: component_ordinal(component)?,
            event_ordinal: component.location_ordinal(OriginalValuePart::Value),
            record_index,
        })
    }

    pub(crate) const fn record_index(&self) -> u32 {
        self.record_index
    }

    pub(crate) const fn ordinal(&self) -> u32 {
        self.ordinal
    }

    pub(crate) fn bind(
        &self,
        context: &CatalogRecordContext<'_>,
        guid: Guid,
    ) -> Result<ComponentOwner, CatalogError> {
        if context.record_position() != Some(self.record_index) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        ComponentOwner::with_ordinal(context, guid, self.record_index, || {
            self.bind_ordinal(context, self.event_ordinal, self.ordinal)
        })
    }

    pub(super) fn bind_ordinal(
        &self,
        context: &CatalogRecordContext<'_>,
        event_ordinal: u64,
        ordinal: u32,
    ) -> Result<SourcedValue<u32>, CatalogError> {
        Ok(context.sources().value_at_subresource(
            context.dataforge(),
            OriginalValuePart::Value.site(&[u64::from(self.record_index), event_ordinal]),
            SourceUseRole::Conversion,
            SourceValue::Present(ordinal),
            true,
        )?)
    }
}

fn component_ordinal(component: &OriginalValueFact<'_, '_, '_>) -> Result<u32, CatalogError> {
    let OriginalValueEdge::Element { ordinal } = component.edge() else {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    };
    Ok(u32::try_from(ordinal).map_err(|_| ExportAccountingError::CounterOverflow)?)
}
