// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use p4kx_export::catalog_queries::{
    BoardCandidateValues, CandidateBoard, CanonicalText, CareerCandidates, CatalogQuerySession,
    CatalogRecordFailure, CatalogRecordSelection, ContractLocationSet, ContractSummary,
    ContractSummaryItemReward, DatasetAvailability, GameTextRef,
    LocalContractGeneratorConfiguration, LocationQuery, PublicNameRef, ValueSelection,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};
use serde::{Serialize, Serializer};

use super::localized_values::LocalizedValues;
use super::query_output::{StagedJson, VersionedValues};
use crate::{catalog_input, exit};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoardValues<'read, 'source> {
    #[serde(flatten)]
    localization: LocalizedValues<'read>,
    boards: &'read [CandidateBoard<'read, 'source>],
    summaries: &'read [ContractSummary<'source>],
    item_rewards: &'read [ContractSummaryItemReward<'source>],
    notice: &'read [usize],
    career: &'read [CareerCandidates<usize>],
    unassigned_career: &'read [usize],
    location_queries: &'read [LocationQuery],
    local_generators: &'read [LocalContractGeneratorConfiguration<'source>],
    location_sets: &'read [ContractLocationSet<'source>],
    public_names: &'read [CanonicalText<'source, PublicNameRef>],
    game_texts: &'read [CanonicalText<'source, GameTextRef>],
    selection: Selection<'read, 'source>,
    evidence: &'read EvidenceStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Selection<'read, 'source> {
    board_availability: DatasetAvailability,
    contract_availability: DatasetAvailability,
    boards: &'read ValueSelection,
    contracts: &'read ValueSelection,
    unreadable_headers: &'read [u32],
    forward_failures: Failures<'read, 'source>,
    survey_failures: Failures<'read, 'source>,
    projection_failures: Failures<'read, 'source>,
    shadowed_candidates: usize,
    diagnostic_count: usize,
}

struct Failures<'read, 'source>(&'read [CatalogRecordFailure<'source>]);

impl Serialize for Failures<'_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Failure<'read> {
            record_index: u32,
            reason: &'read str,
        }
        serializer.collect_seq(self.0.iter().map(|failure| Failure {
            record_index: failure.record().index(),
            reason: failure.reason(),
        }))
    }
}

impl<'read, 'source> From<&'read BoardCandidateValues<'read, 'source>>
    for BoardValues<'read, 'source>
{
    fn from(values: &'read BoardCandidateValues<'read, 'source>) -> Self {
        let summaries = &values.summaries;
        let selection = &summaries.selection;
        Self {
            localization: LocalizedValues::new(
                summaries.build.as_ref(),
                &summaries.requested_languages,
                &summaries.available_languages,
                &summaries.localization_notes,
            ),
            boards: &values.boards,
            summaries: &summaries.rows,
            item_rewards: &summaries.item_rewards,
            notice: &values.notice,
            career: &values.career,
            unassigned_career: &values.unassigned_career,
            location_queries: &summaries.location_queries,
            local_generators: &summaries.local_generators,
            location_sets: &summaries.location_sets,
            public_names: &summaries.public_names,
            game_texts: &summaries.game_texts,
            selection: Selection {
                board_availability: values.board_availability,
                contract_availability: summaries.availability,
                boards: &values.board_selection,
                contracts: &selection.selected,
                unreadable_headers: &selection.unreadable_headers,
                forward_failures: Failures(&selection.forward_failures),
                survey_failures: Failures(&selection.survey_failures),
                projection_failures: Failures(&selection.projection_failures),
                shadowed_candidates: selection.shadowed_candidates.len(),
                diagnostic_count: selection.diagnostics.len(),
            },
            evidence: &values.evidence,
        }
    }
}

pub(super) fn stage(
    session: &CatalogQuerySession<'_>,
    selection: CatalogRecordSelection,
    cancel: &CancelToken,
    output: &mut StagedJson,
    mode: EvidenceMode,
) -> Result<u8> {
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    match mode {
        EvidenceMode::Checked => {
            parsed
                .with_board_candidates(selection, Some(cancel), |snapshot| output.write(&snapshot))
        }
        EvidenceMode::ValuesOnly => {
            parsed
                .values_only()
                .with_board_candidates(selection, Some(cancel), |values| {
                    output.write(&VersionedValues::new(BoardValues::from(&values)))
                })
        }
    }
    .map_err(catalog_input::into_anyhow)??;
    Ok(exit::SUCCESS)
}
