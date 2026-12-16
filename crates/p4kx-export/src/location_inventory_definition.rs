// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, RecordTree, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::authored_fields::Observed;
use super::inventory_container_definition;
use super::prepared_definition::PreparedDefinition;
use super::starmap_object_definition;
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::catalog_table::CatalogTable;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;

pub(crate) const SOURCE_TYPE: &str = "LandingZoneInventory";

/// One physical inventory declaration with its original ordered registration and redirect slots.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::schema_fields::every_field_required)]
pub struct LocationInventory<'source> {
    header: CanonicalRecordHeader<'source>,
    container_params: SourcedValue<CatalogRecordReference>,
    locations: SourcedValue<Vec<SourcedValue<InventoryLocation>>>,
    location_redirects: SourcedValue<Vec<SourcedValue<InventoryLocationRedirect>>>,
}

impl<'source> LocationInventory<'source> {
    /// Identifies the originating physical Record within the Build.
    #[must_use]
    pub const fn header(&self) -> &CanonicalRecordHeader<'source> {
        &self.header
    }

    /// Returns the shared container configuration reference.
    #[must_use]
    pub const fn container_params(&self) -> &SourcedValue<CatalogRecordReference> {
        &self.container_params
    }

    /// Returns registrations in original slot order, including repeated locations.
    #[must_use]
    pub const fn locations(&self) -> &SourcedValue<Vec<SourcedValue<InventoryLocation>>> {
        &self.locations
    }

    /// Returns explicit directed inventory links in original slot order.
    #[must_use]
    pub const fn location_redirects(
        &self,
    ) -> &SourcedValue<Vec<SourcedValue<InventoryLocationRedirect>>> {
        &self.location_redirects
    }
}

/// An authored location registration, independent of map visibility and observed player access.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::schema_fields::every_field_required)]
pub struct InventoryLocation {
    location: SourcedValue<CatalogRecordReference>,
    visible_to_player: SourcedValue<bool>,
    lawful: SourcedValue<bool>,
    impound_location: SourcedValue<bool>,
}

impl InventoryLocation {
    /// Returns the registered Starmap object reference.
    #[must_use]
    pub const fn location(&self) -> &SourcedValue<CatalogRecordReference> {
        &self.location
    }

    /// Returns the inventory registration's visibility flag.
    #[must_use]
    pub const fn visible_to_player(&self) -> &SourcedValue<bool> {
        &self.visible_to_player
    }

    /// Returns the authored lawful flag.
    #[must_use]
    pub const fn lawful(&self) -> &SourcedValue<bool> {
        &self.lawful
    }

    /// Returns the authored impound flag.
    #[must_use]
    pub const fn impound_location(&self) -> &SourcedValue<bool> {
        &self.impound_location
    }

    fn read(
        fields: Observed<'_, '_, '_, '_>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            location: reference(
                fields,
                "location",
                starmap_object_definition::SOURCE_TYPE,
                notes,
            )?,
            visible_to_player: fields.boolean("visibleToPlayer", notes)?,
            lawful: fields.boolean("lawful", notes)?,
            impound_location: fields.boolean("impoundLocation", notes)?,
        })
    }
}

/// One explicit redirect from an access location to an inventory location.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::schema_fields::every_field_required)]
pub struct InventoryLocationRedirect {
    location: SourcedValue<CatalogRecordReference>,
    inventory_location: SourcedValue<CatalogRecordReference>,
}

impl InventoryLocationRedirect {
    /// Returns the original access location reference.
    #[must_use]
    pub const fn location(&self) -> &SourcedValue<CatalogRecordReference> {
        &self.location
    }

    /// Returns the declared destination before following any further redirects.
    #[must_use]
    pub const fn inventory_location(&self) -> &SourcedValue<CatalogRecordReference> {
        &self.inventory_location
    }

    fn read(
        fields: Observed<'_, '_, '_, '_>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            location: reference(
                fields,
                "location",
                starmap_object_definition::SOURCE_TYPE,
                notes,
            )?,
            inventory_location: reference(
                fields,
                "inventoryLocation",
                starmap_object_definition::SOURCE_TYPE,
                notes,
            )?,
        })
    }
}

fn reference(
    fields: Observed<'_, '_, '_, '_>,
    name: &str,
    target: &'static str,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<CatalogRecordReference>, CatalogError> {
    Ok(fields
        .record_link_to(name, target, notes)?
        .map(|link| (*link).into_catalog()))
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<
    (
        PreparedDefinition<'source, LocationInventory<'source>>,
        Vec<FieldError>,
    ),
    CatalogError,
> {
    PreparedDefinition::read_original(tree, input, admission, cancel, |header, fields, notes| {
        LocationInventory::project(SOURCE_TYPE, header, fields, notes)
    })
}

impl<'source> LocationInventory<'source> {
    pub(super) fn project(
        _: &'source str,
        header: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            header,
            container_params: reference(
                fields,
                "containerParams",
                inventory_container_definition::SOURCE_TYPE,
                notes,
            )?,
            locations: fields.class_array_to(
                "locations",
                "InventoryLocation",
                notes,
                InventoryLocation::read,
            )?,
            location_redirects: fields.class_array_to(
                "locationRedirects",
                "LandingZoneInventoryRedirect",
                notes,
                InventoryLocationRedirect::read,
            )?,
        })
    }
}

pub(crate) fn table<'source>(
    forge: &DataForge<'_>,
    mut rows: Vec<PreparedDefinition<'source, LocationInventory<'source>>>,
) -> CatalogTable<LocationInventory<'source>> {
    PreparedDefinition::order(&mut rows);
    PreparedDefinition::table(forge, SOURCE_TYPE, rows)
}
