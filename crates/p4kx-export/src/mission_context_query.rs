// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Localized mission contexts with one decoded physical owner at a time.

use p4kx_extraction::{
    Build, CancelToken, DataForge, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
    SourceUses,
};
use serde::Serialize;

use super::unlocalized_record_query::plan::{LocalizedOwners, Owner};
use super::{
    CatalogRecordCoverage, CatalogRecordSelection, EntitySpawnPool, LocationQuery,
    PublishedNpcPool, ShipSpawnPool, ValueSelection, mission_definitions, values_only,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_query_session::{self, ParsedCatalogQueries};
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::export_diagnostic::ExportSourceRole;
use crate::export_ledger::ExportLedger;
use crate::record_observation::RecordObservation;
use crate::spawn_pools::{PublishedSpawnPools, SpawnPools};
use crate::template_issues::Unknowns;
use crate::template_tag_cache::{DeferredTemplateTags, TemplateTagInput};
use crate::texts::Texts;
use crate::{CatalogError, CatalogReadFailure, Kind};

#[cfg(test)]
#[path = "mission_context_value_tests.rs"]
mod tests;

/// A Template or Broker context that retains its assessment status when detached.
#[derive(Debug, Serialize)]
#[must_use]
#[non_exhaustive]
pub struct MissionContextRow<Row> {
    /// The interpreted context linked to its physical owner.
    #[serde(flatten)]
    pub value: Row,
    /// Field origins and dependency coverage were skipped.
    pub evidence: EvidenceStatus,
}

/// Selected mission contexts and their original arenas without optional assessments.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionContextValues<'source, Row, Definition> {
    /// Installed Archive Build, when known.
    pub build: Option<Build>,
    /// Presence of the owner declaration in the original schema.
    pub availability: DatasetAvailability,
    /// Interpreted contextual rows in GUID and physical Record order.
    pub rows: Vec<MissionContextRow<Row>>,
    /// Original owners, including those whose contextual interpretation failed.
    pub owners: Vec<Definition>,
    /// Distinct referenced ship spawns in content ID order.
    pub ship_spawns: Vec<ShipSpawnPool>,
    /// Distinct referenced NPC spawns in content ID order.
    pub npc_spawns: Vec<PublishedNpcPool>,
    /// Distinct referenced entity spawns in content ID order.
    pub entity_spawns: Vec<EntitySpawnPool>,
    /// Distinct referenced location queries in content ID order.
    pub location_queries: Vec<LocationQuery>,
    /// Protected texts registered by the selected owners.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales actually read for these owners.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes for the locale inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection failures, independent of dependency coverage.
    pub selection: ValueSelection,
    /// Failures encountered while interpreting selected contexts.
    pub contextual_failures: Vec<CatalogReadFailure<'source>>,
    /// Read failures for rewards reached from Broker contexts.
    pub reward_failures: Vec<CatalogReadFailure<'source>>,
    /// Whether a selected context requested Tag ancestry.
    pub tag_ancestry_surveyed: bool,
    /// Read failures observed during that survey.
    pub tag_failures: Vec<CatalogReadFailure<'source>>,
    /// Origin and dependency assessment status for this read.
    pub evidence: EvidenceStatus,
}

pub(super) struct Read<'source, Row, Definition> {
    pub(super) build: Option<Build>,
    pub(super) table: CatalogTable<Row>,
    pub(super) owners: Vec<Definition>,
    pub(super) pools: PublishedSpawnPools,
    pub(super) game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    pub(super) available_languages: Vec<Language>,
    pub(super) localization_notes: Vec<LocalizationNote>,
    pub(super) coverage: CatalogRecordCoverage,
    pub(super) contextual_failures: Vec<CatalogReadFailure<'source>>,
    pub(super) tag_ancestry_surveyed: bool,
    pub(super) tag_failures: Vec<CatalogReadFailure<'source>>,
    pub(super) uses: SourceUses,
}

impl<'source, Row, Definition> Read<'source, Row, Definition> {
    pub(super) fn values(
        self,
        reward_failures: Vec<CatalogReadFailure<'source>>,
    ) -> MissionContextValues<'source, Row, Definition> {
        MissionContextValues {
            build: self.build,
            availability: self.table.availability,
            rows: self
                .table
                .rows
                .into_iter()
                .map(|value| MissionContextRow {
                    value,
                    evidence: EvidenceStatus::Unassessed,
                })
                .collect(),
            owners: self.owners,
            ship_spawns: self.pools.ships,
            npc_spawns: self.pools.npcs,
            entity_spawns: self.pools.entities,
            location_queries: self.pools.locations,
            game_texts: self.game_texts,
            available_languages: self.available_languages,
            localization_notes: self.localization_notes,
            selection: ValueSelection::physical(self.coverage),
            contextual_failures: self.contextual_failures,
            reward_failures,
            tag_ancestry_surveyed: self.tag_ancestry_surveyed,
            tag_failures: self.tag_failures,
            evidence: EvidenceStatus::Unassessed,
        }
    }
}

pub(super) struct Selected<'source, Row, Definition> {
    rows: Vec<Row>,
    pub(super) owners: Vec<Definition>,
    pools: SpawnPools<'source>,
    pub(super) failures: Vec<CatalogReadFailure<'source>>,
    pub(super) unknowns: Unknowns,
}

impl<'source, Row, Definition> Selected<'source, Row, Definition> {
    fn new(mode: EvidenceMode) -> Self {
        Self {
            rows: Vec::new(),
            owners: Vec::new(),
            pools: SpawnPools::default(),
            failures: Vec::new(),
            unknowns: Unknowns::for_mode(mode),
        }
    }

    pub(super) fn append(
        &mut self,
        input: &OriginalCatalogInput<'_, '_>,
        row: Row,
        pools: SpawnPools<'source>,
        ledger: &ExportLedger,
        failures: Vec<CatalogReadFailure<'source>>,
    ) -> bool {
        let incomplete = input.collects_evidence()
            && (!ledger.field_projection_complete(0, 0) || !failures.is_empty());
        self.rows.push(row);
        self.pools.merge(pools);
        self.failures.extend(failures);
        incomplete
    }
}

pub(super) struct Inputs<'source> {
    kind: Kind,
    mode: EvidenceMode,
    build: Option<Build>,
    forge: &'source DataForge<'source>,
    origins: CatalogOrigins,
    texts: Texts<'source>,
    available_languages: Vec<Language>,
    owners: LocalizedOwners<'source>,
    pub(super) cancel: Option<&'source CancelToken>,
}

pub(super) fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    kind: Kind,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    inspect: impl FnOnce(Inputs<'_>) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let (records, coverage) =
            mission_definitions::owner_plan(forge, kind, selection, cancel)?.into_parts();
        let owners = LocalizedOwners::start(records, coverage, cancel, None)?;
        let languages = owners.languages(parsed.languages());
        let localized = entry.localization(archive, languages)?;
        let sources = localized.sources();
        catalog_query_session::checkpoint(cancel)?;
        let origins = values_only::origins(mode, archive, entry, sources)?;
        let available_languages = languages
            .iter()
            .copied()
            .filter(|language| sources.entry(*language).is_some())
            .collect();
        inspect(Inputs {
            kind,
            mode,
            build: archive.build().cloned(),
            forge,
            origins,
            texts: localized.parse()?,
            available_languages,
            owners,
            cancel,
        })
    })
}

impl<'source> Inputs<'source> {
    pub(super) fn read<Row, Definition>(
        self,
        mut append: impl FnMut(
            &mut Selected<'source, Row, Definition>,
            &CatalogProjection<'_, 'source>,
            TemplateTagInput<'_, 'source>,
            Owner<'source>,
        ) -> Result<bool, CatalogError>,
    ) -> Result<Read<'source, Row, Definition>, CatalogError> {
        let Self {
            kind,
            mode,
            build,
            forge,
            origins,
            texts,
            available_languages,
            owners,
            cancel,
        } = self;
        let input = OriginalCatalogInput::new(forge, &origins);
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(kind);
        let tags = DeferredTemplateTags::new(forge, &input, cancel);
        let mut selected = Selected::new(mode);
        let coverage = owners.visit(cancel, |owner, coverage| {
            let index = owner.record.index();
            let original_incomplete = original_incomplete(kind, &input, &owner, cancel)?;
            let incomplete = append(
                &mut selected,
                &projection,
                TemplateTagInput::OnDemand(&tags),
                owner,
            )?;
            if original_incomplete || incomplete {
                coverage.incomplete_fields.push(index);
            }
            Ok(())
        })?;
        let pools = selected.pools.publish(&projection, cancel)?;
        let game_texts = projection.finish_rows()?.game_texts;
        catalog_query_session::checkpoint(cancel)?;
        Ok(Read {
            build,
            table: CatalogTable::new(forge, &[kind.records().type_name], selected.rows),
            owners: selected.owners,
            pools,
            game_texts,
            available_languages,
            localization_notes: texts.into_notes(),
            coverage,
            contextual_failures: selected.failures,
            tag_ancestry_surveyed: tags.was_read(),
            tag_failures: tags.into_failures(),
            uses: origins.uses,
        })
    }
}

fn original_incomplete(
    kind: Kind,
    input: &OriginalCatalogInput<'_, '_>,
    owner: &Owner<'_>,
    cancel: Option<&CancelToken>,
) -> Result<bool, CatalogError> {
    if !input.collects_evidence() {
        return Ok(false);
    }
    let admission = RecordObservation::capture(input, &owner.record)?;
    let original = crate::export_field_walk::inspect_observed(
        Some(input),
        &owner.tree,
        &admission,
        Some(kind),
        ExportSourceRole::Selected,
        cancel,
    )?;
    Ok(!original.field_projection_complete(0, 0))
}
