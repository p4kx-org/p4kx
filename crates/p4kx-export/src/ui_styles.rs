// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::Slots;
use super::style_rules::{StyleEntry, entries};
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_unit_source::{UnitSource, original};
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;

pub(crate) const EXTERNAL: &str = "BuildingBlocks_ExternalColorReference";
const COLOR: &str = "BuildingBlocks_ColorBase";

/// One reusable style definition identified by its physical Record.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct UiStyle<'source> {
    source: CanonicalRecordHeader<'source>,
    entries: Slots<StyleEntry<'source>>,
    color_styles: Slots<UnitSource<'source>>,
    text_field_modifiers: Slots<UnitSource<'source>>,
}

impl<'source> UiStyle<'source> {
    /// Borrows the physical Record identity.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the ordered rules.
    #[must_use]
    pub const fn entries(&self) -> &Slots<StyleEntry<'source>> {
        &self.entries
    }

    /// Borrows the ordered color definitions and external links.
    #[must_use]
    pub const fn color_styles(&self) -> &Slots<UnitSource<'source>> {
        &self.color_styles
    }

    /// Borrows the original text emphasis lists.
    #[must_use]
    pub const fn text_field_modifiers(&self) -> &Slots<UnitSource<'source>> {
        &self.text_field_modifiers
    }

    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            entries: entries(&fields, "entries", notes)?,
            color_styles: fields.strong_pointer_family_array_to(
                "colorStyles",
                COLOR,
                notes,
                original,
            )?,
            text_field_modifiers: fields.class_array_to(
                "textFieldModifiers",
                "BuildingBlocks_TextEmphasisModifierList",
                notes,
                original,
            )?,
        })
    }
}

/// A reusable external color with its concrete source variant.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct UiExternalColor<'source> {
    source: CanonicalRecordHeader<'source>,
    color: SourcedValue<UnitSource<'source>>,
}

impl<'source> UiExternalColor<'source> {
    /// Borrows the physical Record identity.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the color and its source components.
    #[must_use]
    pub const fn color(&self) -> &SourcedValue<UnitSource<'source>> {
        &self.color
    }

    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            color: fields.strong_pointer_family_to("color", COLOR, notes, original)?,
        })
    }
}
