// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    CancelToken, DataForge, DataForgeError, Record, RecordTree, TreeBuilder, Value,
};

use super::notes::{ContractGeneratorProjectionFailure, ContractGeneratorProjectionNote};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;
use crate::catalog_table::CatalogTable;
use crate::contract_generator_definition::{self, DefinitionProjection};
use crate::export_field_error;
use crate::mission_generator::GeneratorDefinition;
use crate::record_observation::RecordObservation;
use crate::source_value_catalog;
use crate::template_field_capture::TemplateFieldCapture;

const GENERATOR: &str = "ContractGenerator";

pub(super) struct SelectedGenerators<'source> {
    pub(super) table: CatalogTable<GeneratorDefinition<'source>>,
    pub(super) coverage: CatalogRecordCoverage,
    pub(super) notes: Vec<ContractGeneratorProjectionNote>,
    pub(super) failures: Vec<ContractGeneratorProjectionFailure>,
}

#[derive(Default)]
struct Projection<'source> {
    rows: Vec<GeneratorDefinition<'source>>,
    notes: Vec<ContractGeneratorProjectionNote>,
    failures: Vec<ContractGeneratorProjectionFailure>,
}

pub(super) fn read<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<SelectedGenerators<'source>, CatalogError> {
    let input = OriginalCatalogInput::new(forge, origins).with_field_diagnostics();
    let checked = input.collects_evidence();
    let mut result = Projection::default();
    let coverage = visit_selected(forge, selection, cancel, |record, tree| {
        let admission = RecordObservation::project(&input, record)?;
        let scope = input.record_scope(record, tree)?;
        let mut incomplete_source = false;
        let indexed = if checked {
            source_value_catalog::read_indexed_arena(&scope, cancel, |site| {
                if let Value::Error(error) = site.value() {
                    incomplete_source |= export_field_error::blocks_projection(*error);
                }
            })?
        } else {
            source_value_catalog::read_indexed_values(&scope, cancel)?
        };
        let capture = TemplateFieldCapture::new(&indexed.facts, &input, &admission)?;
        let projected = contract_generator_definition::read(
            &input,
            tree,
            &indexed.facts,
            indexed.source,
            &capture,
        )?;
        let incomplete = checked
            && (incomplete_source
                || projected.item_error.is_some()
                || projected
                    .notes
                    .iter()
                    .any(|note| note.description().issue.blocks_projection()));
        result.take(record.index(), projected)?;
        Ok(incomplete)
    })?;
    Ok(SelectedGenerators {
        table: CatalogTable::new(forge, &[GENERATOR], result.rows),
        coverage,
        notes: result.notes,
        failures: result.failures,
    })
}

pub(super) fn visit_selected<'source>(
    forge: &'source DataForge<'source>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mut project_incomplete: impl FnMut(
        &Record<'source>,
        &RecordTree<'source>,
    ) -> Result<bool, CatalogError>,
) -> Result<CatalogRecordCoverage, CatalogError> {
    let mut coverage = CatalogRecordCoverage::default();
    let mut trees = TreeBuilder::new();
    selection.for_each(forge, cancel, |record| {
        if !selected(record, &mut coverage) {
            return Ok(());
        }
        checkpoint(cancel)?;
        let tree = match trees.build(record) {
            Ok(tree) => tree,
            Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
            Err(_) => {
                coverage.unreadable_bodies.push(record.index());
                return Ok(());
            }
        };
        if project_incomplete(record, &tree)? {
            coverage.incomplete_fields.push(record.index());
        }
        Ok(())
    })?;
    Ok(coverage)
}

fn selected(record: &Record<'_>, coverage: &mut CatalogRecordCoverage) -> bool {
    let Ok(path) = record.record_path() else {
        if matches!(record.type_name(), Ok(GENERATOR) | Err(_)) {
            coverage.unreadable_headers.push(record.index());
        }
        return false;
    };
    if !contract_generator_definition::matches_path(path, None) {
        return false;
    }
    match record.type_name() {
        Ok(GENERATOR) => true,
        Ok(_) => false,
        Err(_) => {
            coverage.unreadable_headers.push(record.index());
            false
        }
    }
}

impl<'source> Projection<'source> {
    fn take(
        &mut self,
        record_index: u32,
        projected: DefinitionProjection<'source>,
    ) -> Result<(), CatalogError> {
        let DefinitionProjection {
            definition,
            item_error,
            notes,
        } = projected;
        self.notes.extend(
            notes
                .into_iter()
                .map(|note| ContractGeneratorProjectionNote::new(record_index, note)),
        );
        if let Some(error) = item_error {
            let error = match error.downcast::<CatalogError>() {
                Ok(error) => return Err(*error),
                Err(error) => error,
            };
            self.failures
                .push(ContractGeneratorProjectionFailure::new(record_index, error));
        }
        self.rows.push(definition);
        Ok(())
    }
}
