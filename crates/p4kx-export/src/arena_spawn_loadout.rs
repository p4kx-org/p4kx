// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::LAYER;
use super::layer::{ArenaLoadoutPreset, LOADOUT_SET};
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_text_contract::GameTextRef;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_item_components::source_getters;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

/// Authored identity and spawn settings of one game mode.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaSpawnLoadout<'source> {
    source: CanonicalRecordHeader<'source>,
    game_mode_id: SourcedValue<&'source str>,
    display_name: SourcedValue<GameTextRef>,
    spawning: SourcedValue<ArenaSpawning<'source>>,
}

impl<'source> ArenaSpawnLoadout<'source> {
    source_getters! {
        /// Borrows the original `GameMode` Record header.
        source: CanonicalRecordHeader<'source>,
        /// Borrows the authored `EGameModeId` label.
        game_mode_id: SourcedValue<&'source str>,
        /// Borrows the localized mode title reference.
        display_name: SourcedValue<GameTextRef>,
        /// Borrows the original spawning pointer and authored player settings.
        spawning: SourcedValue<ArenaSpawning<'source>>,
    }

    pub(super) fn read(
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            game_mode_id: fields.borrowed_enum_to("id", "EGameModeId", notes)?,
            display_name: fields.protected_locale("locDisplayName", projection, notes)?,
            spawning: fields.declared_pointer("spawning", notes, |fields, notes| {
                ArenaSpawning::read(fields, projection, notes)
            })?,
        })
    }
}

/// Owned `GameMode` spawning declaration and its player spawn branch.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaSpawning<'source> {
    source_type: SourcedValue<&'source str>,
    player_spawn_properties: SourcedValue<ArenaPlayerSpawnProperties<'source>>,
}

impl<'source> ArenaSpawning<'source> {
    source_getters! {
        /// Borrows the concrete type of the original spawning declaration.
        source_type: SourcedValue<&'source str>,
        /// Borrows the player spawn properties within the original declaration.
        player_spawn_properties: SourcedValue<ArenaPlayerSpawnProperties<'source>>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source_type: fields.source_type_value()?,
            player_spawn_properties: fields.declared_class_to(
                "playerSpawnProperties",
                "SEAPlayerSpawnProperties",
                notes,
                |fields, notes| ArenaPlayerSpawnProperties::read(fields, projection, notes),
            )?,
        })
    }
}

/// Loadout setup within the authored player spawn properties.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaPlayerSpawnProperties<'source> {
    loadout_setup: SourcedValue<ArenaLoadoutSetup<'source>>,
}

impl<'source> ArenaPlayerSpawnProperties<'source> {
    source_getters! {
        /// Borrows the original loadout setup pointer and its projection.
        loadout_setup: SourcedValue<ArenaLoadoutSetup<'source>>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            loadout_setup: fields.strong_pointer_family_to(
                "loadoutSetup",
                "SEALoadoutSetup",
                notes,
                |fields, notes| ArenaLoadoutSetup::read(fields, projection, notes),
            )?,
        })
    }
}

/// Authored custom selection policy and forced preset layer.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArenaLoadoutSetup<'source> {
    source_type: SourcedValue<&'source str>,
    load_customization_snapshot: SourcedValue<bool>,
    custom_loadout_in_preset_selection: SourcedValue<&'source str>,
    custom_loadout_display_name: SourcedValue<GameTextRef>,
    #[schemars(extend("x-gameMedia" = true))]
    custom_loadout_icon: SourcedValue<&'source str>,
    custom_loadout: SourcedValue<ArenaLoadoutPreset<'source>>,
    forced_loadout: SourcedValue<Box<SourceRecordReference<'source>>>,
}

impl<'source> ArenaLoadoutSetup<'source> {
    source_getters! {
        /// Borrows the concrete type of the original setup declaration.
        source_type: SourcedValue<&'source str>,
        /// Borrows the authored customization snapshot flag.
        load_customization_snapshot: SourcedValue<bool>,
        /// Borrows the authored custom loadout selection policy label.
        custom_loadout_in_preset_selection: SourcedValue<&'source str>,
        /// Borrows the localized label for the custom selection.
        custom_loadout_display_name: SourcedValue<GameTextRef>,
        /// Borrows the authored custom loadout icon path.
        custom_loadout_icon: SourcedValue<&'source str>,
        /// Borrows the inline custom preset and its default equipment.
        custom_loadout: SourcedValue<ArenaLoadoutPreset<'source>>,
        /// Borrows the original forced layer link with its target identity.
        forced_loadout: SourcedValue<Box<SourceRecordReference<'source>>>,
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source_type: fields.source_type_value()?,
            load_customization_snapshot: fields.boolean("loadCustomizationSnapshot", notes)?,
            custom_loadout_in_preset_selection: fields.borrowed_enum_to(
                "customLoadoutInPresetSelection",
                "EACustomLoadoutInPresetSelection",
                notes,
            )?,
            custom_loadout_display_name: fields.protected_locale(
                "customLoadoutDisplayName",
                projection,
                notes,
            )?,
            custom_loadout_icon: fields.borrowed_string("customLoadoutIcon", notes)?,
            custom_loadout: fields.declared_class_to(
                "customLoadout",
                LOADOUT_SET,
                notes,
                |fields, notes| ArenaLoadoutPreset::read(fields, projection, notes),
            )?,
            forced_loadout: fields.record_link_to("forcedLoadout", LAYER, notes)?,
        })
    }
}
