// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, EvidenceMode, RecordTree};
use schemars::JsonSchema;
use serde::Serialize;

use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::prepared_definition::PreparedDefinition;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, ExportAccountingError};

#[path = "arena_loadout_layer.rs"]
mod layer;
#[path = "arena_spawn_loadout.rs"]
mod spawn;

pub use layer::{
    ArenaLoadoutAttachment, ArenaLoadoutExplicitItem, ArenaLoadoutItemSlot, ArenaLoadoutLayer,
    ArenaLoadoutPreset, ArenaLoadoutTeam,
};
pub use spawn::{ArenaLoadoutSetup, ArenaPlayerSpawnProperties, ArenaSpawnLoadout, ArenaSpawning};

const GAME_MODE: &str = "GameMode";
pub(super) const LAYER: &str = "SEAGlobalSpecialLoadout";
pub(crate) const SOURCE_TYPES: &[&str] = &[GAME_MODE, LAYER];

/// An original game-mode spawn declaration or authored preset layer.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub enum SpawnLoadoutPreset<'source> {
    /// Spawn configuration belonging to a `GameMode` Record.
    Mode(Box<ArenaSpawnLoadout<'source>>),
    /// Shared and team presets belonging to a loadout layer Record.
    Layer(Box<ArenaLoadoutLayer<'source>>),
}

impl<'source> SpawnLoadoutPreset<'source> {
    /// Borrows the physical Record identity for this row.
    #[must_use]
    pub fn source(&self) -> &CanonicalRecordHeader<'source> {
        match self {
            Self::Mode(mode) => mode.source(),
            Self::Layer(layer) => layer.source(),
        }
    }
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<SpawnLoadoutPreset<'source>>, CatalogError> {
    let (row, notes) = PreparedDefinition::read(
        tree,
        projection,
        admission,
        cancel,
        |source, fields, projection, notes| match tree.type_name() {
            GAME_MODE => ArenaSpawnLoadout::read(source, fields, projection, notes)
                .map(|row| SpawnLoadoutPreset::Mode(Box::new(row))),
            LAYER => ArenaLoadoutLayer::read(source, fields, projection, notes)
                .map(|row| SpawnLoadoutPreset::Layer(Box::new(row))),
            _ => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        },
    )?;
    let complete = projection.original().origins().uses.evidence_mode() == EvidenceMode::Checked
        && notes
            .iter()
            .all(|note| !note.description().issue.blocks_projection());
    Ok(ScopedSourceRead::new(
        row.into_definition(),
        notes,
        complete,
    ))
}
