// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::PhysicalComponents;
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::authored_fields::Observed;
use crate::export_field_inspection::ConfigurationInspection;
use crate::schema_fields;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

pub(crate) const SOURCE_TYPE: &str = "BuildingBlocks_Canvas";
pub(super) const WIDGET_TYPE: &str = "BuildingBlocks_WidgetBase";
pub(super) type Slots<T> = SourcedValue<Vec<SourcedValue<T>>>;

/// A canvas with its scene slots in authored order.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct CanvasStyles<'source> {
    source: CanonicalRecordHeader<'source>,
    scene: Slots<CanvasWidgetStyles<'source>>,
}

/// A scene widget's name and ordered Tag references, including explicit null slots.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct CanvasWidgetStyles<'source> {
    name: SourcedValue<&'source str>,
    style_tags: Slots<Box<SourceRecordReference<'source>>>,
}

impl<'source> CanvasWidgetStyles<'source> {
    /// Borrows the authored widget name.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<&'source str> {
        &self.name
    }

    /// Borrows the original style references without compacting null slots.
    #[must_use]
    pub const fn style_tags(&self) -> &Slots<Box<SourceRecordReference<'source>>> {
        &self.style_tags
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            name: fields.borrowed_string("name", notes)?,
            style_tags: fields.record_link_array_to("styleTags", "Tag", notes)?,
        })
    }
}

impl<'source> CanvasStyles<'source> {
    /// Borrows the physical canvas Record's identity.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the original scene slots in source order.
    #[must_use]
    pub const fn scene(&self) -> &Slots<CanvasWidgetStyles<'source>> {
        &self.scene
    }

    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let scene = fields.strong_pointer_family_array_to(
            "scene",
            WIDGET_TYPE,
            notes,
            CanvasWidgetStyles::read,
        )?;
        Ok(Self { source, scene })
    }
}

impl<'source> PhysicalComponents<'_, '_, 'source> {
    pub(super) fn canvas_styles(
        &mut self,
    ) -> Result<CatalogTable<CanvasStyles<'source>>, CatalogError> {
        self.definition_table(
            SOURCE_TYPE,
            ConfigurationInspection::CanvasStyles,
            CanvasStyles::read,
        )
    }
}

#[cfg(test)]
#[path = "canvas_styles_tests.rs"]
mod tests;
