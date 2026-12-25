// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, RecordTree, TagTree};

use super::{
    CandidateCursor, ContractPiece, ContractSource, ObservedPiece, Piece, PieceError,
    ProjectedContracts,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{OriginalFlowFields, OriginalRecordScope};
use crate::catalog_v3::mission_sources::contract_generator_facets::{
    self, AuthoredGeneratorFacets,
};
use crate::catalog_v3::mission_sources::local_contract_generator_configuration::{
    self, LocalContractGeneratorConfiguration,
};
use crate::contract_generator_definition::{self, DefinitionProjection, OccurrenceFacts};
use crate::export_diagnostic::ExportSourceRole;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::mission_entry_source::MissionEntryContext;
use crate::mission_generator::GeneratorDefinition;
use crate::mission_generator::item_reward_results;
use crate::mission_index::demand::DependencyRequired;
use crate::mission_property_set_registry::MissionPropertySetRegistry;
use crate::record_observation::RecordObservation;
use crate::source_fields::{FieldCapture, FieldError};
use crate::source_value_catalog::{self, SourceArenaOutput};
use crate::spawn_layers::RecordSpawns;
use crate::template_field_capture::TemplateFieldCapture;
use crate::{CatalogError, CatalogReadFailure, Kind};

pub(crate) fn project_tree<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    tree: &RecordTree<'source>,
    context: &MissionEntryContext<'_, 'source>,
    role: ExportSourceRole,
    cancel: Option<&CancelToken>,
) -> Result<ObservedPiece<'source>, CatalogError> {
    project_observed(
        input,
        admission,
        tree,
        GeneratorProjection {
            role,
            cancel,
            facets: GeneratorFacets::All,
            tags: context.index.tags(),
        },
        |attempt| attempt(context, &mut CandidateCursor::default()),
    )
}

/// Projects one observed generator against the dependencies available for this attempt.
pub(crate) type ProjectContracts<'read, 'source> = dyn Fn(
        &MissionEntryContext<'_, 'source>,
        &mut CandidateCursor,
    ) -> Result<ProjectedContracts<'source>, PieceError>
    + 'read;

#[derive(Clone, Copy)]
pub(crate) struct GeneratorProjection<'read> {
    pub(crate) role: ExportSourceRole,
    pub(crate) cancel: Option<&'read CancelToken>,
    pub(crate) facets: GeneratorFacets,
    pub(crate) tags: &'read TagTree,
}

impl GeneratorProjection<'_> {
    fn inspect<'source>(
        self,
        input: &OriginalCatalogInput<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        tree: &RecordTree<'source>,
    ) -> Result<ExportLedger, CatalogError> {
        if !input.collects_evidence() {
            admission.check_tree(tree)?;
            crate::catalog_query_session::checkpoint(self.cancel)?;
            return Ok(ExportLedger::default());
        }
        crate::export_field_walk::inspect_observed(
            Some(input),
            tree,
            admission,
            Some(Kind::Contracts),
            self.role,
            self.cancel,
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) enum GeneratorFacets {
    All,
    Contracts,
    Summaries,
}

impl GeneratorFacets {
    fn source<'scope, 'read, 'source>(
        self,
        scope: &'scope OriginalRecordScope<'read, 'source>,
        cancel: Option<&'scope CancelToken>,
    ) -> Result<GeneratorSource<'scope, 'read, 'source>, CatalogError> {
        match self {
            Self::Summaries => Ok(GeneratorSource {
                fields: OriginalFlowFields::read(scope, cancel)?,
                arena: None,
            }),
            Self::All | Self::Contracts => {
                let indexed = source_value_catalog::read_indexed_arena(scope, cancel, |_| {})?;
                Ok(GeneratorSource {
                    fields: indexed.facts,
                    arena: Some(indexed.source),
                })
            }
        }
    }
}

struct GeneratorSource<'scope, 'read, 'source> {
    fields: OriginalFlowFields<'scope, 'read, 'source>,
    arena: Option<SourceArenaOutput<'source>>,
}

pub(crate) fn project_observed<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    tree: &RecordTree<'source>,
    options: GeneratorProjection<'_>,
    resolve: impl FnOnce(
        &ProjectContracts<'_, 'source>,
    ) -> Result<ProjectedContracts<'source>, PieceError>,
) -> Result<ObservedPiece<'source>, CatalogError> {
    let GeneratorProjection {
        role,
        cancel,
        facets,
        ..
    } = options;
    let mut ledger = options.inspect(input, admission, tree)?;
    let scope = input.record_scope(admission.record(), tree)?;
    let GeneratorSource { fields, arena } = facets.source(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&fields, input, admission)?;
    let (definition, OccurrenceFacts { item_error, notes }) = if let Some(arena) = arena {
        let DefinitionProjection {
            definition,
            item_error,
            notes,
        } = contract_generator_definition::read(input, tree, &fields, arena, &capture)?;
        (Some(definition), OccurrenceFacts { item_error, notes })
    } else {
        (
            None,
            contract_generator_definition::occurrence_facts(&fields, &capture)?,
        )
    };
    let mut authored = authored_facets(facets, input, tree, &fields, &capture, notes)?;
    crate::source_projection_notes::record(
        Kind::Contracts,
        role,
        admission,
        tree,
        std::mem::take(&mut authored.notes),
        &mut ledger,
    )?;
    let projected = item_error.map_or_else(
        || {
            resolve_generator(
                admission,
                tree,
                &options,
                &fields,
                &capture,
                &authored.local_generators,
                resolve,
            )
        },
        Err,
    );
    if projected
        .as_ref()
        .is_err_and(|error| error.is::<DependencyRequired>())
    {
        return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
    }
    finish_observed(projected, admission, role, definition, authored, ledger)
}

fn resolve_generator<'source>(
    admission: &RecordObservation<'_, 'source>,
    tree: &RecordTree<'source>,
    options: &GeneratorProjection<'_>,
    fields: &OriginalFlowFields<'_, '_, 'source>,
    capture: &dyn FieldCapture<'source>,
    local: &[LocalContractGeneratorConfiguration<'source>],
    resolve: impl FnOnce(
        &ProjectContracts<'_, 'source>,
    ) -> Result<ProjectedContracts<'source>, PieceError>,
) -> Result<ContractPiece<'source>, PieceError> {
    if options.cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(CatalogError::Cancelled.into());
    }
    let registry =
        MissionPropertySetRegistry::new_observed(admission, tree, options.tags, capture)?;
    let mut projected = resolve(&|context, cursor| {
        let source = ContractSource {
            cursor,
            local,
            tree,
            spawns: RecordSpawns::new(context.index.tags(), tree, capture)?,
            property_sets: &registry,
        };
        super::project(admission, context, fields, source)
    })?;
    let item_rewards = if matches!(options.facets, GeneratorFacets::Summaries)
        && options.role == ExportSourceRole::Selected
    {
        let links = projected
            .contracts
            .iter()
            .flat_map(|row| row.base.item_reward_results.iter())
            .filter_map(|link| link.value().copied());
        item_reward_results::read_linked(fields, links)?
    } else {
        Vec::new()
    };
    let (property_sets, descriptions) = registry.finish();
    projected.pools.merge(descriptions);
    Ok(ContractPiece {
        projected,
        property_sets,
        item_rewards,
    })
}

fn finish_observed<'source>(
    projected: Result<ContractPiece<'source>, PieceError>,
    admission: &RecordObservation<'_, 'source>,
    role: ExportSourceRole,
    definition: Option<GeneratorDefinition<'source>>,
    authored: AuthoredGeneratorFacets<'source>,
    mut ledger: ExportLedger,
) -> Result<ObservedPiece<'source>, CatalogError> {
    let piece = match projected {
        Ok(piece) => {
            crate::mission_ledger::observe(
                &mut ledger,
                admission,
                role,
                SourceDisposition::Projected,
                None,
            )?;
            Piece::Contracts(Box::new(piece))
        }
        Err(error) => match error.downcast::<CatalogError>() {
            Ok(error) => return Err(*error),
            Err(error) => {
                crate::mission_ledger::observe(
                    &mut ledger,
                    admission,
                    role,
                    SourceDisposition::ProjectionFailed,
                    Some(error.as_ref()),
                )?;
                Piece::Failed(CatalogReadFailure::of(admission.record(), error.as_ref()))
            }
        },
    };
    Ok(ObservedPiece {
        piece,
        definition,
        scenario_requirements: authored.scenario_requirements,
        local_generators: authored.local_generators,
        ledger,
    })
}

fn authored_facets<'source>(
    facets: GeneratorFacets,
    input: &OriginalCatalogInput<'_, 'source>,
    tree: &RecordTree<'source>,
    fields: &OriginalFlowFields<'_, '_, 'source>,
    capture: &dyn FieldCapture<'source>,
    mut notes: Vec<FieldError>,
) -> Result<AuthoredGeneratorFacets<'source>, CatalogError> {
    match facets {
        GeneratorFacets::All => {
            contract_generator_facets::read(input, tree, fields, capture, notes)
        }
        GeneratorFacets::Contracts | GeneratorFacets::Summaries => Ok(AuthoredGeneratorFacets {
            local_generators: local_contract_generator_configuration::read(
                input, tree, fields, capture, &mut notes,
            )?,
            notes,
            ..AuthoredGeneratorFacets::default()
        }),
    }
}
