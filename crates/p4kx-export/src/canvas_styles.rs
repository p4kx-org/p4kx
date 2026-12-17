// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use self::style_rules::{BrandStyle, StyleEntry, StyleGroup};
use super::PhysicalComponents;
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::authored_fields::Observed;
use crate::export_field_inspection::ConfigurationInspection;
use crate::schema_fields;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

#[path = "style_rules.rs"]
pub(crate) mod style_rules;
#[path = "ui_styles.rs"]
pub(crate) mod ui_styles;

pub(crate) const SOURCE_TYPE: &str = "BuildingBlocks_Canvas";
pub(super) const WIDGET_TYPE: &str = "BuildingBlocks_WidgetBase";
pub(super) type Slots<T> = SourcedValue<Vec<SourcedValue<T>>>;

/// A canvas with ordered brand rules and widget styles.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct CanvasStyles<'source> {
    style: SourcedValue<Box<SourceRecordReference<'source>>>,
    brand_styles: Slots<BrandStyle<'source>>,
    default_styles: SourcedValue<StyleGroup<'source>>,
    embedded_styles: Slots<StyleEntry<'source>>,
    library: Slots<CanvasWidgetStyles<'source>>,
    source: CanonicalRecordHeader<'source>,
    scene: Slots<CanvasWidgetStyles<'source>>,
}

/// A scene or library widget's style tags and inline rules.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct CanvasWidgetStyles<'source> {
    inline_styles: Slots<StyleEntry<'source>>,
    name: SourcedValue<&'source str>,
    style_tags: Slots<Box<SourceRecordReference<'source>>>,
}

impl<'source> CanvasWidgetStyles<'source> {
    /// Borrows the inline rules for this widget.
    #[must_use]
    pub const fn inline_styles(&self) -> &Slots<StyleEntry<'source>> {
        &self.inline_styles
    }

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
            inline_styles: style_rules::entries(&fields, "inlineStyles", notes)?,
            name: fields.borrowed_string("name", notes)?,
            style_tags: fields.record_link_array_to("styleTags", "Tag", notes)?,
        })
    }
}

impl<'source> CanvasStyles<'source> {
    /// Borrows the canvas's shared style reference.
    #[must_use]
    pub const fn style(&self) -> &SourcedValue<Box<SourceRecordReference<'source>>> {
        &self.style
    }

    /// Borrows the ordered brand overrides.
    #[must_use]
    pub const fn brand_styles(&self) -> &Slots<BrandStyle<'source>> {
        &self.brand_styles
    }

    /// Borrows the default rules.
    #[must_use]
    pub const fn default_styles(&self) -> &SourcedValue<StyleGroup<'source>> {
        &self.default_styles
    }

    /// Borrows the rules embedded in this canvas.
    #[must_use]
    pub const fn embedded_styles(&self) -> &Slots<StyleEntry<'source>> {
        &self.embedded_styles
    }

    /// Borrows the library widgets in authored order.
    #[must_use]
    pub const fn library(&self) -> &Slots<CanvasWidgetStyles<'source>> {
        &self.library
    }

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
        Ok(Self {
            source,
            scene,
            style: fields.record_link_to("style", style_rules::STYLE, notes)?,
            brand_styles: fields.class_array_to(
                "brandStyles",
                "BuildingBlocks_BrandStyles",
                notes,
                BrandStyle::read,
            )?,
            default_styles: fields.declared_class_to(
                "defaultStyles",
                "BuildingBlocks_DefaultStyles",
                notes,
                StyleGroup::read,
            )?,
            embedded_styles: style_rules::entries(&fields, "embeddedStyles", notes)?,
            library: fields.strong_pointer_family_array_to(
                "library",
                WIDGET_TYPE,
                notes,
                CanvasWidgetStyles::read,
            )?,
        })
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

#[cfg(test)]
#[path = "ui_style_tests.rs"]
mod style_tests;
