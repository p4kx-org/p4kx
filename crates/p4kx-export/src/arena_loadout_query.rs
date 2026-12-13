// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, Language, RecordTree};
use serde::ser::SerializeStruct as _;
use serde::{Serialize, Serializer};

use super::{ComponentDefinitionSnapshot, Query};
use crate::CatalogError;
use crate::catalog_projection::{CatalogProjection, TextOwner};
use crate::catalog_queries::{
    CandidateLocalizationNote, CatalogLanguageSelection, CatalogQuerySession,
    CatalogRecordSelection, ParsedCatalogQueries, QueryBuild,
};
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::component_definition_sources::{Definition, arena_loadouts};
use crate::record_observation::RecordObservation;

pub use arena_loadouts::{
    ArenaLoadoutAttachment, ArenaLoadoutExplicitItem, ArenaLoadoutItemSlot, ArenaLoadoutLayer,
    ArenaLoadoutPreset, ArenaLoadoutSetup, ArenaLoadoutTeam, ArenaPlayerSpawnProperties,
    ArenaSpawnLoadout, ArenaSpawning, SpawnLoadoutPreset,
};

struct SpawnLoadoutPresets;

impl Definition for SpawnLoadoutPresets {
    type Row<'source> = SpawnLoadoutPreset<'source>;
    const SOURCE_TYPES: &'static [&'static str] = arena_loadouts::SOURCE_TYPES;
    const TEXT_OWNER: Option<TextOwner> = Some(TextOwner::SpawnLoadoutPresets);

    fn project<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Self::Row<'source>>, CatalogError> {
        arena_loadouts::read(tree, projection, admission, cancel)
    }
}

definition_query!(
    SpawnLoadoutPresets, SpawnLoadoutPreset, SpawnLoadoutPresetsSnapshot,
    with_spawn_loadout_presets, with_spawn_loadout_presets_from, languages; languages
);

impl Serialize for SpawnLoadoutPresetsSnapshot<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let build = self.build().map(QueryBuild::from);
        let requested: Vec<_> = self
            .requested_languages()
            .iter()
            .copied()
            .map(Language::code)
            .collect();
        let available: Vec<_> = self
            .available_languages()
            .iter()
            .copied()
            .map(Language::code)
            .collect();
        let localization_notes: Vec<_> = self
            .localization_notes()
            .iter()
            .map(CandidateLocalizationNote::from)
            .collect();

        let mut wire = serializer.serialize_struct("SpawnLoadoutPresetsSnapshot", 10)?;
        wire.serialize_field("version", &1_u32)?;
        wire.serialize_field("build", &build)?;
        wire.serialize_field("availability", &self.availability())?;
        wire.serialize_field("rows", self.rows())?;
        wire.serialize_field("gameTexts", self.game_texts())?;
        wire.serialize_field("requestedLanguages", &requested)?;
        wire.serialize_field("availableLanguages", &available)?;
        wire.serialize_field("localizationNotes", &localization_notes)?;
        wire.serialize_field("coverage", self.coverage())?;
        wire.serialize_field("dependencyCoverage", self.definition_discovery())?;
        wire.end()
    }
}
