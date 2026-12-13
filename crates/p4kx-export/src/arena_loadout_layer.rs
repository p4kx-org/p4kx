// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_text_contract::GameTextRef;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_item_components::source_getters;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

pub(super) const LOADOUT_SET: &str = "SEALoadoutSet";

type OrderedSlots<T> = SourcedValue<Vec<SourcedValue<T>>>;
type RecordLink<'source> = SourcedValue<Box<SourceRecordReference<'source>>>;

/// Shared and team-scoped presets from one authored layer Record.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutLayer<'source> {
    source: CanonicalRecordHeader<'source>,
    shared_loadouts: OrderedSlots<ArenaLoadoutPreset<'source>>,
    team_loadouts: OrderedSlots<ArenaLoadoutTeam<'source>>,
}

impl<'source> ArenaLoadoutLayer<'source> {
    source_getters! {
        /// Borrows the physical layer Record header.
        source: CanonicalRecordHeader<'source>,
        /// Borrows shared presets in authored order.
        shared_loadouts: OrderedSlots<ArenaLoadoutPreset<'source>>,
        /// Borrows team preset collections in authored order.
        team_loadouts: OrderedSlots<ArenaLoadoutTeam<'source>>,
    }

    pub(super) fn read(
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            shared_loadouts: fields.class_array_to(
                "sharedLoadouts",
                LOADOUT_SET,
                notes,
                |fields, notes| ArenaLoadoutPreset::read(fields, projection, notes),
            )?,
            team_loadouts: fields.class_array_to(
                "teamLoadouts",
                "SEALoadoutCollection",
                notes,
                |fields, notes| ArenaLoadoutTeam::read(fields, projection, notes),
            )?,
        })
    }
}

/// Ordered preset collection in one authored team slot.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutTeam<'source> {
    available_loadouts: OrderedSlots<ArenaLoadoutPreset<'source>>,
}

impl<'source> ArenaLoadoutTeam<'source> {
    source_getters! {
        /// Borrows the available presets in authored order.
        available_loadouts: OrderedSlots<ArenaLoadoutPreset<'source>>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            available_loadouts: fields.class_array_to(
                "availableLoadouts",
                LOADOUT_SET,
                notes,
                |fields, notes| ArenaLoadoutPreset::read(fields, projection, notes),
            )?,
        })
    }
}

/// One authored preset with localized presentation and ordered item slots.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutPreset<'source> {
    display_name: SourcedValue<GameTextRef>,
    #[schemars(extend("x-gameMedia" = true))]
    icon: SourcedValue<&'source str>,
    item_slots: OrderedSlots<ArenaLoadoutItemSlot<'source>>,
}

impl<'source> ArenaLoadoutPreset<'source> {
    source_getters! {
        /// Borrows the localized preset name reference.
        display_name: SourcedValue<GameTextRef>,
        /// Borrows the authored preset icon path.
        icon: SourcedValue<&'source str>,
        /// Borrows item slots in authored order.
        item_slots: OrderedSlots<ArenaLoadoutItemSlot<'source>>,
    }

    pub(super) fn read(
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            display_name: fields.protected_locale("displayName", projection, notes)?,
            icon: fields.borrowed_string("icon", notes)?,
            item_slots: fields.class_array_to(
                "itemSlots",
                "SEALoadoutItem",
                notes,
                ArenaLoadoutItemSlot::read,
            )?,
        })
    }
}

/// An authored preset slot and its nested equipment declarations.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutItemSlot<'source> {
    #[serde(rename = "itemSlot")]
    slot: SourcedValue<&'source str>,
    #[serde(rename = "itemClass")]
    item: RecordLink<'source>,
    #[serde(rename = "itemAttachments")]
    attachments: OrderedSlots<ArenaLoadoutAttachment<'source>>,
    #[serde(rename = "itemExplicit")]
    explicit_items: OrderedSlots<ArenaLoadoutExplicitItem<'source>>,
}

impl<'source> ArenaLoadoutItemSlot<'source> {
    source_getters! {
        /// Borrows the declared slot enum label.
        slot: SourcedValue<&'source str>,
        /// Borrows the original item Record link.
        item: RecordLink<'source>,
        /// Borrows ordered item attachments.
        attachments: OrderedSlots<ArenaLoadoutAttachment<'source>>,
        /// Borrows ordered explicit item-port bindings.
        explicit_items: OrderedSlots<ArenaLoadoutExplicitItem<'source>>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            slot: fields.borrowed_declared_enum("itemSlot", notes)?,
            item: fields.record_link("itemClass", notes)?,
            attachments: fields.class_array_to(
                "itemAttachements",
                "SEALoadoutAttachment",
                notes,
                ArenaLoadoutAttachment::read,
            )?,
            explicit_items: fields.class_array_to(
                "itemExplicit",
                "SEALoadoutExplicit",
                notes,
                ArenaLoadoutExplicitItem::read,
            )?,
        })
    }
}

/// One attachment in an authored preset slot.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutAttachment<'source> {
    attachment_slot: SourcedValue<&'source str>,
    attachment_class: RecordLink<'source>,
}

impl<'source> ArenaLoadoutAttachment<'source> {
    source_getters! {
        /// Borrows the authored attachment slot label.
        attachment_slot: SourcedValue<&'source str>,
        /// Borrows the original attachment Record link.
        attachment_class: RecordLink<'source>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            attachment_slot: fields.borrowed_declared_enum("attachmentSlot", notes)?,
            attachment_class: fields.record_link("attachementClass", notes)?,
        })
    }
}

/// One explicit item port and original Record link within a preset slot.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutExplicitItem<'source> {
    item_port: SourcedValue<&'source str>,
    item_class: RecordLink<'source>,
}

impl<'source> ArenaLoadoutExplicitItem<'source> {
    source_getters! {
        /// Borrows the authored item-port name.
        item_port: SourcedValue<&'source str>,
        /// Borrows the original item Record link.
        item_class: RecordLink<'source>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            item_port: fields.borrowed_string("itemPort", notes)?,
            item_class: fields.record_link("itemClass", notes)?,
        })
    }
}
