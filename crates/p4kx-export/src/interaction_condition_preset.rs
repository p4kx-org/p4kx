// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::catalog_v3::interaction_source::{self, InteractionList};
use crate::schema_fields;
use crate::source_fields::FieldError;

pub(crate) const SOURCE_TYPE: &str = "InteractionConditionPreset";
pub(super) const CONDITION_TYPE: &str = "InteractionConditionParams";

/// A shared physical preset with separate, ordered interaction and hiding predicates.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct InteractionConditionPreset<'source> {
    source: CanonicalRecordHeader<'source>,
    conditions: InteractionList<InteractionCondition<'source>>,
    condition_to_hide_params: InteractionList<InteractionCondition<'source>>,
}

impl<'source> InteractionConditionPreset<'source> {
    /// Borrows the original preset identity, including its GUID and physical Record index.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows all activation slots, including repeated and null conditions.
    #[must_use]
    pub const fn conditions(&self) -> &InteractionList<InteractionCondition<'source>> {
        &self.conditions
    }

    /// Borrows all hiding slots in their authored order.
    #[must_use]
    pub const fn condition_to_hide_params(
        &self,
    ) -> &InteractionList<InteractionCondition<'source>> {
        &self.condition_to_hide_params
    }

    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let mut predicates = |name| {
            fields.strong_pointer_family_array_to(
                name,
                CONDITION_TYPE,
                notes,
                InteractionCondition::read,
            )
        };
        Ok(Self {
            source,
            conditions: predicates("conditions")?,
            condition_to_hide_params: predicates("conditionToHideParams")?,
        })
    }
}

/// A concrete predicate with its inherited display and original subtype-specific members.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct InteractionCondition<'source> {
    #[serde(flatten)]
    source: UnitSource<'source>,
    condition_display: SourcedValue<InteractionConditionDisplay<'source>>,
}

impl<'source> InteractionCondition<'source> {
    /// Borrows the concrete type and original predicate subtree, including nested operands.
    #[must_use]
    pub const fn source(&self) -> &UnitSource<'source> {
        &self.source
    }

    /// Borrows the inherited display pointer with its original availability state.
    #[must_use]
    pub const fn condition_display(&self) -> &SourcedValue<InteractionConditionDisplay<'source>> {
        &self.condition_display
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let condition_display = fields.strong_pointer_family_to(
            "conditionDisplay",
            "ConditionDisplayParams",
            notes,
            InteractionConditionDisplay::read,
        )?;
        let source = UnitSource::read(fields, [("conditionDisplay", condition_display.state())])?;
        Ok(Self {
            source,
            condition_display,
        })
    }
}

/// Authored display policy and optional feedback for a blocked interaction.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
pub struct InteractionConditionDisplay<'source> {
    #[serde(flatten)]
    source: UnitSource<'source>,
    exclusive_display: SourcedValue<bool>,
    blocked_text: SourcedValue<UnitSource<'source>>,
    blocked_cursor: SourcedValue<UnitSource<'source>>,
    blocked_color: SourcedValue<UnitSource<'source>>,
    blocked_hint: SourcedValue<UnitSource<'source>>,
    auto_store_option: SourcedValue<UnitSource<'source>>,
    blocked_interaction_attempt_monologue: SourcedValue<UnitSource<'source>>,
}

impl<'source> InteractionConditionDisplay<'source> {
    /// Borrows the display's concrete type and any additional members.
    #[must_use]
    pub const fn source(&self) -> &UnitSource<'source> {
        &self.source
    }

    /// Borrows the original display exclusivity flag.
    #[must_use]
    pub const fn exclusive_display(&self) -> &SourcedValue<bool> {
        &self.exclusive_display
    }

    /// Borrows the original blocked text parameters.
    #[must_use]
    pub const fn blocked_text(&self) -> &SourcedValue<UnitSource<'source>> {
        &self.blocked_text
    }

    /// Borrows the original blocked cursor parameters.
    #[must_use]
    pub const fn blocked_cursor(&self) -> &SourcedValue<UnitSource<'source>> {
        &self.blocked_cursor
    }

    /// Borrows the original color selectors and their references.
    #[must_use]
    pub const fn blocked_color(&self) -> &SourcedValue<UnitSource<'source>> {
        &self.blocked_color
    }

    /// Borrows the original blocked hint parameters.
    #[must_use]
    pub const fn blocked_hint(&self) -> &SourcedValue<UnitSource<'source>> {
        &self.blocked_hint
    }

    /// Borrows the authored auto-store option.
    #[must_use]
    pub const fn auto_store_option(&self) -> &SourcedValue<UnitSource<'source>> {
        &self.auto_store_option
    }

    /// Borrows the authored monologue for blocked attempts.
    #[must_use]
    pub const fn blocked_interaction_attempt_monologue(
        &self,
    ) -> &SourcedValue<UnitSource<'source>> {
        &self.blocked_interaction_attempt_monologue
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let exclusive_display = fields.boolean("exclusiveDisplay", notes)?;
        let mut pointer = |name| fields.declared_pointer(name, notes, interaction_source::original);
        let blocked_text = pointer("blockedText")?;
        let blocked_cursor = pointer("blockedCursor")?;
        let blocked_color = pointer("blockedColor")?;
        let blocked_hint = pointer("blockedHint")?;
        let auto_store_option = pointer("autoStoreOption")?;
        let blocked_interaction_attempt_monologue = pointer("blockedInteractionAttemptMonologue")?;
        let source = UnitSource::read(
            fields,
            [
                ("exclusiveDisplay", exclusive_display.state()),
                ("blockedText", blocked_text.state()),
                ("blockedCursor", blocked_cursor.state()),
                ("blockedColor", blocked_color.state()),
                ("blockedHint", blocked_hint.state()),
                ("autoStoreOption", auto_store_option.state()),
                (
                    "blockedInteractionAttemptMonologue",
                    blocked_interaction_attempt_monologue.state(),
                ),
            ],
        )?;
        Ok(Self {
            source,
            exclusive_display,
            blocked_text,
            blocked_cursor,
            blocked_color,
            blocked_hint,
            auto_store_option,
            blocked_interaction_attempt_monologue,
        })
    }
}
