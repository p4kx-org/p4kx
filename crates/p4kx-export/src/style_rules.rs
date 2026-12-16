// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::Slots;
use crate::CatalogError;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_unit_source::{UnitSource, original};
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

pub(crate) const STYLE: &str = "BuildingBlocks_Style";
const ENTRY: &str = "BuildingBlocks_StyleEntry";

pub(super) fn entries<'source>(
    fields: &Observed<'_, '_, '_, 'source>,
    name: &str,
    notes: &mut Vec<FieldError>,
) -> Result<Slots<StyleEntry<'source>>, CatalogError> {
    fields.class_array_to(name, ENTRY, notes, StyleEntry::read)
}

/// A brand's selector and override rules.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct BrandStyle<'source> {
    brand_identifier: SourcedValue<Box<SourceRecordReference<'source>>>,
    #[serde(flatten)]
    styles: StyleGroup<'source>,
}

impl<'source> BrandStyle<'source> {
    /// Borrows the style identifying this brand.
    #[must_use]
    pub const fn brand_identifier(&self) -> &SourcedValue<Box<SourceRecordReference<'source>>> {
        &self.brand_identifier
    }

    /// Borrows the group's shared style and local entries.
    #[must_use]
    pub const fn styles(&self) -> &StyleGroup<'source> {
        &self.styles
    }

    pub(super) fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            brand_identifier: fields.record_link_to("brandIdentifier", STYLE, notes)?,
            styles: StyleGroup::read(fields, notes)?,
        })
    }
}

/// Shared and local rules for a default or brand style.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct StyleGroup<'source> {
    shared_styles: SourcedValue<Box<SourceRecordReference<'source>>>,
    entries: Slots<StyleEntry<'source>>,
}

impl<'source> StyleGroup<'source> {
    /// Borrows the optional shared style link.
    #[must_use]
    pub const fn shared_styles(&self) -> &SourcedValue<Box<SourceRecordReference<'source>>> {
        &self.shared_styles
    }

    /// Borrows the ordered rules.
    #[must_use]
    pub const fn entries(&self) -> &Slots<StyleEntry<'source>> {
        &self.entries
    }

    pub(super) fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            shared_styles: fields.record_link_to("sharedStyles", STYLE, notes)?,
            entries: entries(&fields, "entries", notes)?,
        })
    }
}

/// One rule with ordered selector lists and polymorphic actions.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct StyleEntry<'source> {
    name: SourcedValue<&'source str>,
    conditions_list: Slots<StyleConditionList<'source>>,
    modifiers: Slots<UnitSource<'source>>,
    transitions: Slots<UnitSource<'source>>,
}

impl<'source> StyleEntry<'source> {
    /// Borrows the authored rule name.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<&'source str> {
        &self.name
    }

    /// Borrows the condition lists in authored order.
    #[must_use]
    pub const fn conditions_list(&self) -> &Slots<StyleConditionList<'source>> {
        &self.conditions_list
    }

    /// Borrows the modifiers and their typed operands.
    #[must_use]
    pub const fn modifiers(&self) -> &Slots<UnitSource<'source>> {
        &self.modifiers
    }

    /// Borrows the transition definitions.
    #[must_use]
    pub const fn transitions(&self) -> &Slots<UnitSource<'source>> {
        &self.transitions
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            name: fields.borrowed_string("name", notes)?,
            conditions_list: fields.class_array_to(
                "conditionsList",
                "BuildingBlocks_StyleConditionList",
                notes,
                StyleConditionList::read,
            )?,
            modifiers: fields.strong_pointer_family_array_to(
                "modifiers",
                "BuildingBlocks_FieldModifierBase",
                notes,
                original,
            )?,
            transitions: fields.strong_pointer_family_array_to(
                "transitions",
                "BuildingBlocks_FieldTransitionBase",
                notes,
                original,
            )?,
        })
    }
}

/// One selector group with an independent value arena per condition.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct StyleConditionList<'source> {
    name: SourcedValue<&'source str>,
    conditions: Slots<UnitSource<'source>>,
}

impl<'source> StyleConditionList<'source> {
    /// Borrows the condition list's name.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<&'source str> {
        &self.name
    }

    /// Borrows the condition roots and their nested operand slots.
    #[must_use]
    pub const fn conditions(&self) -> &Slots<UnitSource<'source>> {
        &self.conditions
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            name: fields.borrowed_string("name", notes)?,
            conditions: fields.strong_pointer_family_array_to(
                "conditions",
                "BuildingBlocks_StyleSelectorConditionBase",
                notes,
                original,
            )?,
        })
    }
}
