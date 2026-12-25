// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    Archive, CancelToken, CanonicalReadObserver, DataForge, EvidenceMode, EvidenceStatus, Language,
    SourceUses,
};

use super::{BlueprintPoolSnapshot, BlueprintPoolValues};
use crate::CatalogError;
use crate::Kind;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::blueprints::Plan;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, ValueSelection, values_only,
};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::catalog_v3::industry_modules::blueprint_pool_tables::BlueprintPoolTables;
use crate::catalog_v3::industry_modules::{blueprint_pool_definition, blueprint_pool_tables};
use crate::record_observation::RecordObservation;

pub(super) fn with_parsed<T>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    observer: Option<Arc<dyn CanonicalReadObserver>>,
    inspect: impl FnOnce(BlueprintPoolSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    Query {
        archive,
        entry,
        forge,
        selection,
        languages: &[],
        cancel,
    }
    .run(observer, inspect)
}

pub(super) struct Query<'query> {
    pub(super) archive: &'query Archive,
    pub(super) entry: CatalogQuerySource<'query>,
    pub(super) forge: &'query DataForge<'query>,
    pub(super) selection: CatalogRecordSelection,
    pub(super) languages: &'query [Language],
    pub(super) cancel: Option<&'query CancelToken>,
}

struct Pools<'source> {
    tables: BlueprintPoolTables<'source>,
    game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    coverage: CatalogRecordCoverage,
}

impl Query<'_> {
    pub(super) fn run<T>(
        &self,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        inspect: impl FnOnce(BlueprintPoolSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(EvidenceMode::Checked, observer, |data, uses| {
            let source_inventory = uses.finish_with(|| checkpoint(self.cancel))?;
            checkpoint(self.cancel)?;
            Ok(inspect(BlueprintPoolSnapshot {
                build: self.archive.build().cloned(),
                availability: data.tables.definitions.availability,
                rows: data.tables.definitions.rows,
                weights: data.tables.weights.rows,
                game_texts: data.game_texts,
                source_inventory,
                coverage: data.coverage,
            }))
        })
    }

    pub(super) fn values<T>(
        &self,
        inspect: impl FnOnce(BlueprintPoolValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(EvidenceMode::ValuesOnly, None, |data, _| {
            checkpoint(self.cancel)?;
            Ok(inspect(BlueprintPoolValues {
                build: self.archive.build().cloned(),
                availability: data.tables.definitions.availability,
                rows: data.tables.definitions.rows,
                weights: data.tables.weights.rows,
                game_texts: data.game_texts,
                selection: ValueSelection::physical(data.coverage),
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }

    fn project<T>(
        &self,
        mode: EvidenceMode,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        finish: impl FnOnce(Pools<'_>, &SourceUses) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        let plan = Plan::pools(self.forge, self.selection, self.cancel, observer)?;
        let languages = plan.languages(self.languages);
        let localized = self.entry.localization(self.archive, languages)?;
        checkpoint(self.cancel)?;
        let origins = match (mode, languages.is_empty()) {
            (EvidenceMode::Checked, true) => self.entry.records(self.archive)?,
            (EvidenceMode::ValuesOnly, true) => self.entry.record_values(self.archive)?,
            (_, false) => {
                values_only::origins(mode, self.archive, self.entry, localized.sources())?
            }
        };
        let input = OriginalCatalogInput::new(self.forge, &origins);
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection =
            CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::BlueprintPools);
        let (rows, coverage) = plan.project(self.cancel, |owner, coverage| {
            let admission = RecordObservation::project(&input, &owner.record)?;
            let read =
                blueprint_pool_definition::read(&owner.tree, &projection, &admission, self.cancel)?;
            if input.collects_evidence()
                && (!read.complete
                    || read
                        .notes
                        .iter()
                        .any(|note| note.description().issue.blocks_projection()))
            {
                coverage.incomplete_fields.push(owner.record.index());
            }
            Ok(read.prepared)
        })?;
        let tables = blueprint_pool_tables::tables(self.forge, rows, Vec::new());
        let game_texts = projection.finish_rows()?.game_texts;
        finish(
            Pools {
                tables,
                game_texts,
                coverage,
            },
            &origins.uses,
        )
    }
}
