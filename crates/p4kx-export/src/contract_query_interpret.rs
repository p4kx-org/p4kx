// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, Record, RecordTree};

use super::ContractQueryCoverage;
use super::dependencies::{Dependencies, Inputs};
use super::read::{Projected, Transaction, take_observed};
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_v3::tag_catalog::{self, CapturedTags, TagConsumers};
use crate::export_diagnostic::ExportSourceRole;
use crate::export_ledger::ExportLedger;
use crate::mission_entry_source::MissionEntryContext;
use crate::mission_index::demand::DependencyRequired;
use crate::mission_index::{MissionIndex, read::CachedTree};
use crate::missions::record_read::{
    GeneratorFacets, GeneratorProjection, ObservedPiece, Piece, ProjectContracts,
    ProjectedContracts, project_observed,
};
use crate::record_observation::RecordObservation;
use crate::record_read::ReadError;
use crate::spawn_pools::SpawnPools;
use crate::{CatalogError, CatalogReadFailure, ExportAccountingError, Kind};

pub(super) struct Interpreter<'context, 'source> {
    forge: &'source DataForge<'source>,
    projection: &'context CatalogProjection<'context, 'source>,
    tags: CapturedTags<'context, 'source>,
    index: MissionIndex<'source>,
    dependencies: Dependencies<'source>,
    facets: GeneratorFacets,
    cancel: Option<&'context CancelToken>,
}

impl<'context, 'source> Interpreter<'context, 'source> {
    pub(super) fn new(
        forge: &'source DataForge<'source>,
        projection: &'context CatalogProjection<'context, 'source>,
        cancel: Option<&'context CancelToken>,
        facets: GeneratorFacets,
    ) -> Result<Self, CatalogError> {
        let captured = tag_catalog::read(
            forge,
            projection.original(),
            cancel,
            TagConsumers {
                contracts: true,
                paints: false,
            },
        )?;
        let dependencies_tags = captured
            .dependencies
            .ok_or(ExportAccountingError::ConflictingTagTrace)?;
        let mut index = MissionIndex::read_cached_records(
            projection.original(),
            &captured.context,
            dependencies_tags,
            std::iter::empty::<(Record<'source>, CachedTree<'_, 'source>)>(),
            cancel,
        )?;
        let dependencies = Dependencies::new(forge, cancel)?;
        index.set_query_dependencies(dependencies.prepared.clone());
        Ok(Self {
            forge,
            projection,
            tags: captured.context,
            index,
            dependencies,
            facets,
            cancel,
        })
    }

    pub(super) fn generator(
        &mut self,
        tree: &RecordTree<'source>,
        selected: bool,
        transaction: &mut Transaction<'source>,
        output: &mut Projected<'source>,
        coverage: &mut ContractQueryCoverage<'source>,
    ) -> Result<(), CatalogError> {
        let role = if selected {
            ExportSourceRole::Selected
        } else {
            ExportSourceRole::Dependency
        };
        crate::catalog_query_session::checkpoint(self.cancel)?;
        let original = self.projection.original();
        let record = self
            .forge
            .record(tree.record_index())
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let admission = RecordObservation::capture(original, &record)?;
        let mut registry = CatalogTextRegistry::default();
        let tags = self.tags.tree_owner();
        let observed = project_observed(
            original,
            &admission,
            tree,
            GeneratorProjection {
                role,
                cancel: self.cancel,
                facets: self.facets,
                tags: tags.tree(),
            },
            |attempt| self.resolve(attempt, &mut registry, coverage),
        )?;
        let staged = self.projection.with_text_registry(&registry);
        self.complete(observed, &staged, selected, transaction, output, coverage)
    }

    fn resolve(
        &mut self,
        attempt: &ProjectContracts<'_, 'source>,
        registry: &mut CatalogTextRegistry<'source>,
        coverage: &mut ContractQueryCoverage<'source>,
    ) -> Result<ProjectedContracts<'source>, ReadError> {
        loop {
            crate::catalog_query_session::checkpoint(self.cancel)?;
            self.dependencies.prepared.begin_attempt()?;
            let projection = self
                .projection
                .with_text_registry(registry)
                .for_kind(Kind::Contracts);
            let places = self.dependencies.places();
            let context = MissionEntryContext {
                index: &self.index,
                projection: &projection,
                places: &places,
                cancel: self.cancel,
            };
            let request = match attempt(&context) {
                Ok(piece) => return Ok(piece),
                Err(error) => error.downcast::<DependencyRequired>()?,
            };
            // Provisional text registrations belong only to the discarded attempt.
            *registry = CatalogTextRegistry::default();
            let place_registry = CatalogTextRegistry::default();
            let place_projection = CatalogProjection::new(
                self.projection.legacy_texts(),
                self.projection.original(),
                &place_registry,
            );
            let inputs = Inputs {
                original: self.projection.original(),
                tags: &self.tags,
                places: &place_projection,
                cancel: self.cancel,
            };
            self.dependencies
                .prepare(request.key, &inputs, &mut self.index, coverage)?;
        }
    }

    fn complete(
        &self,
        observed: ObservedPiece<'source>,
        staged: &CatalogProjection<'_, 'source>,
        selected: bool,
        transaction: &mut Transaction<'source>,
        output: &mut Projected<'source>,
        coverage: &mut ContractQueryCoverage<'source>,
    ) -> Result<(), CatalogError> {
        crate::catalog_query_session::checkpoint(self.cancel)?;
        let publish_texts = selected && matches!(&observed.piece, Piece::Contracts(_));
        take_observed(observed, selected, transaction, output, coverage)?;
        if publish_texts {
            let consulted = self.dependencies.prepared.consulted()?;
            self.dependencies
                .publish_place_names(&consulted, self.projection, self.cancel)?;
            self.projection.commit_text_registrations(staged)?;
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
    ) -> (
        SpawnPools<'source>,
        Vec<CatalogReadFailure<'source>>,
        ExportLedger,
    ) {
        self.index.take_template_results()
    }
}

#[cfg(test)]
#[path = "contract_query_transaction_tests.rs"]
mod tests;
