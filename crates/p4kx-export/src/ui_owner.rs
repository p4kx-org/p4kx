// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::ComponentKind;
use crate::CatalogError;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::component_sources::physical_component;
use crate::catalog_v3::item_component_owner::ComponentOwner;
use crate::export_field_inspection::ConfigurationInspection;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;

pub(super) const KIND: ComponentKind = ComponentKind {
    source_type: "UIOwnerEntityComponentParams",
    inspection: ConfigurationInspection::UiOwner,
};

physical_component!(UiOwners, UiOwner, KIND);

/// The authored UI load distance on one physical Entity component.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct UiOwner<'source> {
    #[serde(flatten)]
    owner: ComponentOwner,
    source_type: SourcedValue<&'source str>,
    load_distance: SourcedValue<ResourceFloat32>,
}

impl<'source> UiOwner<'source> {
    /// Borrows the physical owning Record and original component slot.
    #[must_use]
    pub const fn owner(&self) -> &ComponentOwner {
        &self.owner
    }

    /// Borrows the original component type.
    #[must_use]
    pub const fn source_type(&self) -> &SourcedValue<&'source str> {
        &self.source_type
    }

    /// Borrows the stored load distance with its exact floating-point bits.
    #[must_use]
    pub const fn load_distance(&self) -> &SourcedValue<ResourceFloat32> {
        &self.load_distance
    }

    pub(super) fn read(
        owner: ComponentOwner,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            owner,
            source_type: fields.source_type_value()?,
            load_distance: fields.single("loadDistance", notes)?,
        })
    }
}
