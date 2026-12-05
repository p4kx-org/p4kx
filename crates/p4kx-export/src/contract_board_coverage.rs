// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;

use super::{
    CatalogReadFailure, CatalogRecordCoverage, ContractSummaries, DatasetAvailability,
    MissionBoardSnapshot,
};

/// One unreadable physical dependency with its original failure reason.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CandidateFailure<'a> {
    /// Physical record position in this archive.
    pub record_index: u32,
    /// Original cause chain.
    pub reason: &'a str,
}

/// Read coverage for both independent candidate sources.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CandidateCoverage<'a> {
    /// Availability of the board provider family.
    pub board_availability: DatasetAvailability,
    /// Availability of the contract generator family.
    pub contract_availability: DatasetAvailability,
    /// Selected board owner read failures.
    pub boards: &'a CatalogRecordCoverage,
    /// Contract generator read failures.
    pub contracts: &'a CatalogRecordCoverage,
    /// Unreadable dependency headers.
    pub unreadable_headers: &'a [u32],
    /// Forward dependency failures.
    pub forward_failures: Vec<CandidateFailure<'a>>,
    /// Reverse dependency failures.
    pub survey_failures: Vec<CandidateFailure<'a>>,
    /// Projection failures.
    pub projection_failures: Vec<CandidateFailure<'a>>,
    /// Number of candidates superseded by canonical selection.
    pub shadowed_candidates: usize,
    /// Number of diagnostic entries in the detailed summary query.
    pub diagnostic_count: usize,
}

impl<'a> CandidateCoverage<'a> {
    pub(super) fn new(
        boards: &'a MissionBoardSnapshot<'_>,
        summaries: &'a ContractSummaries<'_>,
    ) -> Self {
        let coverage = &summaries.coverage;
        let dependencies = &coverage.dependencies;
        Self {
            board_availability: boards.availability(),
            contract_availability: summaries.availability,
            boards: boards.coverage(),
            contracts: &coverage.selected,
            unreadable_headers: &dependencies.unreadable_headers,
            forward_failures: failures(&dependencies.forward_failures),
            survey_failures: failures(&dependencies.survey_failures),
            projection_failures: failures(&coverage.projection_failures),
            shadowed_candidates: coverage.shadowed_candidates.len(),
            diagnostic_count: coverage.diagnostics.len(),
        }
    }
}

fn failures<'a>(rows: &'a [CatalogReadFailure<'_>]) -> Vec<CandidateFailure<'a>> {
    rows.iter()
        .map(|row| CandidateFailure {
            record_index: row.record().index(),
            reason: row.reason(),
        })
        .collect()
}
