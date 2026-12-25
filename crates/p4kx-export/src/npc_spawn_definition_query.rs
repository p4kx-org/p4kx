// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to authored NPC spawn definitions.

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus, SourceInventory,
    SourceUses,
};

use super::unlocalized_record_query::plan::Plan;
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, ValueSelection,
    ValuesOnly,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session::{self, CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::npc_spawn_definitions::{NpcSpawnDefinitions, NpcSpawnDefinitionsPick};
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

pub use crate::catalog_v3::npc_spawn_definitions::{
    AssignmentKind, AutoSpawnClass, AutoSpawnData, AutoSpawnDefinition, AutoSpawnSet,
    AutoSpawnSetEntry, ClassSelector, EncounterIndex, EncounterIndexEntry, NpcArchetypeDefinition,
    NpcArchetypeWeight, NpcClassPoolDefinition, NpcClassPoolEntry, NpcIdentityBranch,
    NpcSpawnDefinitionRows, SetEntryData, SpawnAssignment, SpawnInventory, SpawnLimits, SpawnTags,
};

/// Selects one canonical authored NPC spawn definition family.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum NpcSpawnDefinitionFamily {
    /// Selects `definitions.npcArchetypes`.
    Archetypes,
    /// Selects `definitions.npcClassPools`.
    ClassPools,
    /// Selects `definitions.autoSpawns`.
    Spawns,
    /// Selects `definitions.autoSpawnSets`.
    Sets,
    /// Selects `definitions.encounterIndices`.
    Encounters,
}

impl NpcSpawnDefinitionFamily {
    const fn kind(self) -> Kind {
        match self {
            Self::Archetypes => Kind::NpcArchetypes,
            Self::ClassPools => Kind::NpcClassPools,
            Self::Spawns => Kind::AutoSpawns,
            Self::Sets => Kind::AutoSpawnSets,
            Self::Encounters => Kind::EncounterIndices,
        }
    }
}

/// Selected original NPC spawn rows and their physical source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct NpcSpawnDefinitionSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the selected source family.
    pub availability: DatasetAvailability,
    /// Canonical rows ordered by GUID then physical Record index.
    pub rows: NpcSpawnDefinitionRows<'source>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable, incomplete and skipped Records within the selected scope.
    pub coverage: CatalogRecordCoverage,
}

/// Authored NPC spawn definitions without field origins or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct NpcSpawnDefinitionValues<'source> {
    /// The installed Archive build, when available.
    pub build: Option<Build>,
    /// Presence of the requested family in the schema.
    pub availability: DatasetAvailability,
    /// Definitions in canonical GUID and physical Record order.
    pub rows: NpcSpawnDefinitionRows<'source>,
    /// Unreadable records and excluded leftovers.
    pub selection: ValueSelection,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

/// Supplies one original NPC spawn family without following referenced Record bodies.
/// Publish consumer-owned results after this function succeeds.
///
/// # Errors
/// Returns Archive, accounting, source-evidence or cancellation errors.
pub fn with_npc_spawn_definitions<T>(
    archive: &Archive,
    family: NpcSpawnDefinitionFamily,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(NpcSpawnDefinitionSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_npc_spawn_definitions(family, selection, cancel, inspect)
}

/// Supplies one original NPC spawn family from an already decoded Archive Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_npc_spawn_definitions_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    family: NpcSpawnDefinitionFamily,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(NpcSpawnDefinitionSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_npc_spawn_definitions(family, selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies one original NPC spawn family through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_npc_spawn_definitions`].
    pub fn with_npc_spawn_definitions<T>(
        &self,
        family: NpcSpawnDefinitionFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(NpcSpawnDefinitionSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_npc_spawn_definitions(family, selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies one original NPC spawn family from the parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_npc_spawn_definitions`].
    pub fn with_npc_spawn_definitions<T>(
        &self,
        family: NpcSpawnDefinitionFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(NpcSpawnDefinitionSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self,
            family.kind(),
            selection,
            cancel,
            EvidenceMode::Checked,
            |batch, uses| {
                let source_inventory =
                    uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(NpcSpawnDefinitionSnapshot {
                    build: batch.build,
                    availability: batch.availability,
                    rows: batch.rows,
                    source_inventory,
                    coverage: batch.coverage,
                }))
            },
        )
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies a selected NPC spawn family without following referenced bodies or assessing origins.
    ///
    /// # Errors
    /// Returns input, accounting, Archive-change or cancellation errors.
    pub fn with_npc_spawn_definitions<T>(
        &self,
        family: NpcSpawnDefinitionFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(NpcSpawnDefinitionValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self.parsed,
            family.kind(),
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, _| {
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(NpcSpawnDefinitionValues {
                    build: batch.build,
                    availability: batch.availability,
                    rows: batch.rows,
                    selection: ValueSelection::physical(batch.coverage),
                    evidence: EvidenceStatus::Unassessed,
                }))
            },
        )
    }
}

struct Batch<'source> {
    build: Option<Build>,
    availability: DatasetAvailability,
    rows: NpcSpawnDefinitionRows<'source>,
    coverage: CatalogRecordCoverage,
}

fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    kind: Kind,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(Batch<'_>, &SourceUses) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let Plan {
            owners,
            mut coverage,
        } = Plan::read(forge, kind, selection, cancel, None)?;
        let origins = match mode {
            EvidenceMode::Checked => entry.records(archive)?,
            EvidenceMode::ValuesOnly => entry.record_values(archive)?,
        };
        let input = OriginalCatalogInput::new(forge, &origins);
        let mut rows = NpcSpawnDefinitions::default();
        let availability = if owners.is_empty() {
            DatasetAvailability::from_source_declarations(forge, |name| {
                name == kind.records().type_name
            })
        } else {
            DatasetAvailability::Available
        };
        for owner in owners {
            catalog_query_session::checkpoint(cancel)?;
            let admission = RecordObservation::project(&input, &owner.record)?;
            let (row, notes) =
                NpcSpawnDefinitionsPick::read(kind, &owner.tree, &input, &admission, cancel)?;
            if input.collects_evidence()
                && notes
                    .iter()
                    .any(|note| note.description().issue.blocks_projection())
            {
                coverage.incomplete_fields.push(owner.record.index());
            }
            rows.push(row);
        }
        rows.order();
        let rows = rows.into_query_rows(kind)?;
        finish(
            Batch {
                build: archive.build().cloned(),
                availability,
                rows,
                coverage,
            },
            &origins.uses,
        )
    })
}
