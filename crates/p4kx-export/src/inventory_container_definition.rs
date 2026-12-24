// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{
    CancelToken, DataForge, Guid, Record, RecordTree, SourceUses, SourceValue, SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::authored_fields::Observed;
use super::inventory_container_type::{self, InventoryContainerType};
use super::inventory_dimensions::InventoryVector3;
use super::inventory_item_type_filter::{self, InventoryItemTypeFilter};
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::CapturedNumber;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_table::CatalogTable;
use crate::record_observation::RecordObservation;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;
use crate::template_field_capture::TemplateFieldCapture;
use crate::{CatalogError, ExportAccountingError};

pub(crate) const SOURCE_TYPE: &str = "InventoryContainer";

/// One physical authored inventory storage definition.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct InventoryContainerDefinition<'source> {
    #[serde(flatten)]
    source: CanonicalRecordHeader<'source>,
    excluded_item_sub_types: SourcedValue<Vec<SourcedValue<InventoryItemTypeFilter<'source>>>>,
    interior_dimensions: SourcedValue<InventoryVector3<'source>>,
    inventory_type: SourcedValue<InventoryContainerType<'source>>,
    additional_fields: SourceArenaOutput<'source>,
}

pub(crate) struct PreparedInventoryContainer<'source> {
    definition: InventoryContainerDefinition<'source>,
    pub(crate) physical_guid: Guid,
    pub(crate) physical_index: u32,
    pub(crate) physical_path: &'source str,
    pub(crate) numbers: Vec<CapturedNumber>,
}

impl<'source> PreparedInventoryContainer<'source> {
    pub(crate) fn into_definition(self) -> InventoryContainerDefinition<'source> {
        self.definition
    }

    pub(super) const fn definition(&self) -> &InventoryContainerDefinition<'source> {
        &self.definition
    }

    pub(super) const fn inventory_type(&self) -> &SourcedValue<InventoryContainerType<'source>> {
        self.definition.inventory_type()
    }

    pub(super) const fn interior_dimensions(&self) -> &SourcedValue<InventoryVector3<'source>> {
        self.definition.interior_dimensions()
    }
}

impl<'source> InventoryContainerDefinition<'source> {
    /// Borrows the original physical definition header.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the original ordered item-type restrictions.
    #[must_use]
    pub const fn excluded_item_sub_types(
        &self,
    ) -> &SourcedValue<Vec<SourcedValue<InventoryItemTypeFilter<'source>>>> {
        &self.excluded_item_sub_types
    }

    /// Borrows the original interior dimensions.
    #[must_use]
    pub const fn interior_dimensions(&self) -> &SourcedValue<InventoryVector3<'source>> {
        &self.interior_dimensions
    }

    /// Borrows the original concrete inventory policy.
    #[must_use]
    pub const fn inventory_type(&self) -> &SourcedValue<InventoryContainerType<'source>> {
        &self.inventory_type
    }

    /// Borrows other authored values on this physical definition.
    #[must_use]
    pub const fn additional_fields(&self) -> &SourceArenaOutput<'source> {
        &self.additional_fields
    }

    fn read(
        header: CanonicalRecordHeader<'source>,
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let excluded_item_sub_types = read_exclusions(source, notes)?;
        let interior_dimensions = source.declared_class_to(
            "interiorDimensions",
            "Vec3",
            notes,
            InventoryVector3::read,
        )?;
        let inventory_type = read_inventory_type(source, notes)?;
        let additional_fields = source.authored_members_except([
            ("excludedItemSubTypes", excluded_item_sub_types.state()),
            ("interiorDimensions", interior_dimensions.state()),
            ("inventoryType", inventory_type.state()),
        ])?;
        Ok(Self {
            source: header,
            excluded_item_sub_types,
            interior_dimensions,
            inventory_type,
            additional_fields,
        })
    }
}

pub(crate) fn storage_policy<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    record: &Record<'source>,
    originals: &OriginalFlowFields<'_, '_, 'source>,
) -> Result<SourcedValue<bool>, CatalogError> {
    let admission = RecordObservation::capture(input, record)?;
    let capture = TemplateFieldCapture::new(originals, input, &admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(originals, input, &capture, &numbers);
    let mut notes = Vec::new();
    let policy = read_inventory_type(fields, &mut notes)?;
    let exclusions = read_exclusions(fields, &mut notes)?;
    open_freight(&policy, &exclusions, &input.origins().uses)
}

fn read_inventory_type<'source>(
    fields: Observed<'_, '_, '_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<InventoryContainerType<'source>>, CatalogError> {
    fields.strong_pointer_family_to(
        "inventoryType",
        inventory_container_type::BASE,
        notes,
        InventoryContainerType::read,
    )
}

fn read_exclusions<'source>(
    fields: Observed<'_, '_, '_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<Vec<SourcedValue<InventoryItemTypeFilter<'source>>>>, CatalogError> {
    fields.class_array_to(
        "excludedItemSubTypes",
        inventory_item_type_filter::SOURCE_TYPE,
        notes,
        InventoryItemTypeFilter::read,
    )
}

pub(crate) fn open_freight(
    policy: &SourcedValue<InventoryContainerType<'_>>,
    exclusions: &SourcedValue<Vec<SourcedValue<InventoryItemTypeFilter<'_>>>>,
    sources: &SourceUses,
) -> Result<SourcedValue<bool>, CatalogError> {
    let mut origins = vec![policy.origin(), exclusions.origin()];
    let permits = if let Some(InventoryContainerType::Open { source }) = policy.value() {
        let overrides = source.override_storable_item_types();
        origins.push(overrides.origin());
        overrides.value().is_some_and(Vec::is_empty)
            && exclusions.value().is_some_and(|filters| {
                filters.iter().all(|filter| {
                    origins.push(filter.origin());
                    let Some(restriction) = filter.value() else {
                        return false;
                    };
                    let item_type = restriction.item_type();
                    origins.push(item_type.origin());
                    item_type
                        .value()
                        .copied()
                        .is_some_and(super::cargo_source::unrelated_exclusion)
                })
            })
    } else {
        false
    };
    Ok(sources.value_with_origins(SourceValue::Present(permits), &origins)?)
}

/// Reads one selected inventory Record with its original field occurrences.
pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(PreparedInventoryContainer<'source>, Vec<FieldError>), CatalogError> {
    if tree.type_name() != SOURCE_TYPE {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(&originals, input, &capture, &numbers);
    let mut notes = Vec::new();
    let header = CanonicalRecordHeader::read(tree, projection.origins())?;
    let definition = InventoryContainerDefinition::read(header, fields, &mut notes)?;
    Ok((
        PreparedInventoryContainer {
            definition,
            physical_guid: tree.guid(),
            physical_index: tree.record_index(),
            physical_path: tree.record_path(),
            numbers: numbers.into_inner(),
        },
        notes,
    ))
}

/// Builds the definition table in canonical GUID and physical Record order.
pub(crate) fn table<'source>(
    forge: &DataForge<'_>,
    rows: Vec<PreparedInventoryContainer<'source>>,
) -> CatalogTable<InventoryContainerDefinition<'source>> {
    CatalogTable::new(
        forge,
        &[SOURCE_TYPE],
        rows.into_iter()
            .map(PreparedInventoryContainer::into_definition)
            .collect(),
    )
}
