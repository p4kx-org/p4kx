// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::PaintTagIndex;
use p4kx_extraction::{Build, CancelToken, EvidenceStatus};

use super::value_fleet::Fleet;
use super::{
    Paint, PaintCompatibilityRow, PaintFleetValues, PaintLinkSelection, PaintSelection, owners,
    visit,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{CatalogRecordSelection, ValueSelection, ValuesOnly};
use crate::catalog_query_session;
use crate::item::paint_input::OwnerScope;

/// One Paint and its fitting Ships without an assessment of source coverage.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct PaintCompatibilityValues {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Canonical compatibility for one unambiguous owner with readable operands.
    pub row: Option<Paint>,
    /// Matching physical owners, including ambiguous GUIDs.
    pub paint_record_indices: Vec<u32>,
    /// Physical Ships aligned with the row's Ship GUIDs.
    pub ship_record_indices: Vec<u32>,
    /// Physical selection failures and development leftovers among Items.
    pub paint_records: ValueSelection,
    /// Item Record indices with unreadable attachment selection, type or Paint tags.
    pub failed_paint_inputs: Vec<u32>,
    /// Observed fleet issues, absent when no fleet was read.
    pub fleet: Option<PaintFleetValues>,
    /// Source and dependency assessment skipped for this query.
    pub evidence: EvidenceStatus,
}

/// Physical selection and row counts for an unassessed Paint visit.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct PaintCompatibilityValueSummary {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Physical Paint rows delivered to the visitor.
    pub row_count: usize,
    /// Physical selection failures and development leftovers among Items.
    pub paint_records: ValueSelection,
    /// Item Record indices with unreadable attachment selection, type or Paint tags.
    pub failed_paint_inputs: Vec<u32>,
    /// Observed fleet issues, absent when no fleet was read.
    pub fleet: Option<PaintFleetValues>,
    /// Source and dependency assessment skipped for this query.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Reads one Paint without asserting absence or complete compatibility.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn read_paint_compatibility(
        &self,
        selection: PaintSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<PaintCompatibilityValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let survey = owners::read(&input, selection.records(), OwnerScope::Confirmed, cancel)?;
            let mut result = PaintCompatibilityValues {
                build: archive.build().cloned(),
                row: None,
                paint_record_indices: survey.candidates.iter().map(|owner| owner.index).collect(),
                ship_record_indices: Vec::new(),
                paint_records: ValueSelection::physical(survey.records),
                failed_paint_inputs: survey.failed_inputs,
                fleet: None,
                evidence: EvidenceStatus::Unassessed,
            };
            if let [owner] = survey.candidates.as_slice()
                && !owner.inputs.failed_input
            {
                let fleet = Fleet::read(archive, &input, cancel)?;
                let index = PaintTagIndex::new(fleet.tags.tree());
                let projected = fleet.matches.project(&owner.candidate()?, &index, cancel)?;
                result.ship_record_indices = projected
                    .owners
                    .into_iter()
                    .map(|ship| ship.record_index)
                    .collect();
                result.row = Some(projected.row);
                result.fleet = Some(fleet.diagnostics);
            }
            Ok(result)
        })
    }

    /// Visits selected Paint values in canonical GUID and physical Record order.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_paint_compatibility<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
    ) -> Result<PaintCompatibilityValueSummary, E> {
        self.visit_paint_links(PaintLinkSelection::Paints(selection), cancel, visit)
    }

    /// Visits each matching Paint with all its observed Ships and authored palette slots.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_paint_links<E: From<CatalogError>>(
        &self,
        selection: PaintLinkSelection,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
    ) -> Result<PaintCompatibilityValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let origins = entry.record_values(archive)?;
                let input = OriginalCatalogInput::new(forge, &origins);
                let mut survey =
                    owners::read(&input, selection.owners(), OwnerScope::Observed, cancel)?;
                survey.candidates.retain(|owner| {
                    selection.selects_appearance(owner.inputs.appearance.as_deref())
                });
                let mut result = PaintCompatibilityValueSummary {
                    build: archive.build().cloned(),
                    row_count: 0,
                    paint_records: ValueSelection::physical(survey.records),
                    failed_paint_inputs: survey.failed_inputs,
                    fleet: None,
                    evidence: EvidenceStatus::Unassessed,
                };
                if survey.candidates.is_empty() {
                    return Ok(result);
                }
                let paints = visit::ordered_candidates(&mut survey.candidates)?;
                let fleet = Fleet::read(archive, &input, cancel)?;
                let index = PaintTagIndex::new(fleet.tags.tree());
                for paint in &paints {
                    catalog_query_session::checkpoint(cancel)?;
                    let projected = fleet.matches.project(paint, &index, cancel)?;
                    let row = PaintCompatibilityRow::new(paint.record_index(), &projected);
                    if matches!(selection, PaintLinkSelection::Vehicle(_))
                        && !selection.matches(&row)
                    {
                        continue;
                    }
                    visit(row)?;
                    result.row_count += 1;
                }
                result.fleet = Some(fleet.diagnostics);
                Ok(result)
            })
    }
}
