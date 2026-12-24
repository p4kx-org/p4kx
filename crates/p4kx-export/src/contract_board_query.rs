// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, EvidenceStatus, Language, LocalizationNote,
};
use serde::Serialize;

use super::board_index::{BoardSelection, CareerCandidates, Groups};
use super::summary::find_item_reward;
use super::{
    ContractLocationSet, ContractSummaries, ContractSummary, ContractSummaryValues, LocationQuery,
};
use crate::catalog_queries::equipment::mission_boards::{MissionBoard, MissionBoardSnapshot};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::mission_generator::item_reward_results::{
    ContractItemRewardResult, ContractSummaryItemReward,
};
use crate::source_value_catalog::SourceValueRef;
use crate::{CatalogError, CatalogReadFailure};

#[path = "contract_board_coverage.rs"]
mod coverage;
pub use coverage::{CandidateCoverage, CandidateFailure};

/// Localization input with a decoding or parsing issue.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CandidateLocalizationNote<'a> {
    /// Original input path.
    pub path: &'a str,
    /// Whether decoding lost information.
    pub lossy: bool,
    /// Number of skipped entries.
    pub skipped: usize,
}

impl<'a> From<&'a LocalizationNote> for CandidateLocalizationNote<'a> {
    fn from(note: &'a LocalizationNote) -> Self {
        Self {
            path: note.path(),
            lossy: note.is_lossy(),
            skipped: note.skipped(),
        }
    }
}

/// One physical mission board with optional static candidate links.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct CandidateBoard<'read, 'source> {
    /// Original component, including the guild, faction slots and resolution states.
    pub board: &'read MissionBoard<'source>,
    /// Absent when the board type or faction list cannot be interpreted.
    pub selection: Option<BoardSelection>,
}

/// Static board candidates with shared zero-based row references for this response only.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BoardCandidateSnapshot<'read, 'source> {
    /// Version of this query response.
    pub version: u32,
    /// Identity of the queried archive, when available.
    pub build: Option<crate::catalog_queries::QueryBuild<'read>>,
    /// Selected board components in source order.
    pub boards: Vec<CandidateBoard<'read, 'source>>,
    /// Canonical contract rows in catalog order, including rows outside both board families.
    pub summaries: &'read [ContractSummary<'source>],
    /// Typed item rewards referenced by the summaries, ordered by physical source.
    pub item_rewards: &'read [ContractSummaryItemReward<'source>],
    /// Summary indices for every Notice board.
    pub notice: Vec<usize>,
    /// Shared Career groups in order of first encounter across summaries and selected boards.
    pub career: Vec<CareerCandidates<usize>>,
    /// Career summary indices without an explicit handler faction.
    pub unassigned_career: Vec<usize>,
    /// Authored queries referenced by summaries.
    pub location_queries: &'read [LocationQuery],
    /// Original local configuration for referenced handlers, ordered by Record and array slot.
    pub local_generators:
        &'read [crate::catalog_queries::LocalContractGeneratorConfiguration<'source>],
    /// Shared property sets referenced by summaries.
    pub location_sets: &'read [ContractLocationSet<'source>],
    /// Public names referenced by summaries.
    pub public_names: &'read [CanonicalText<'source, PublicNameRef>],
    /// Protected game texts referenced by summaries.
    pub game_texts: &'read [CanonicalText<'source, GameTextRef>],
    /// Requested locale codes.
    pub requested_languages: Vec<&'static str>,
    /// Locale codes actually read.
    pub available_languages: Vec<&'static str>,
    /// Localization input issues.
    pub localization_notes: Vec<CandidateLocalizationNote<'read>>,
    /// Independent board and contract read coverage.
    pub coverage: CandidateCoverage<'read>,
}

impl<'source> BoardCandidateSnapshot<'_, 'source> {
    /// Resolves an item reward link in a summary from this snapshot.
    #[must_use]
    pub fn item_reward(
        &self,
        row: &ContractSummary<'_>,
        link: SourceValueRef,
    ) -> Option<&ContractItemRewardResult<'source>> {
        find_item_reward(self.item_rewards, row, link)
    }
}

/// Static board links and summary values without origin or completeness assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct BoardCandidateValues<'read, 'source> {
    /// Selected board components in source order.
    pub boards: Vec<CandidateBoard<'read, 'source>>,
    /// Presence of the board declaration in the original schema.
    pub board_availability: DatasetAvailability,
    /// Physical selection failures for the requested boards.
    pub board_selection: ValueSelection,
    /// All summaries, their shared lookups and their independent selection facts.
    pub summaries: ContractSummaryValues<'source>,
    /// Summary indices for every Notice board.
    pub notice: Vec<usize>,
    /// Shared Career groups in first-encounter order.
    pub career: Vec<CareerCandidates<usize>>,
    /// Career indices without an explicit handler faction.
    pub unassigned_career: Vec<usize>,
    /// Origin and dependency assessment status for both reads.
    pub evidence: EvidenceStatus,
}

struct Candidates<'read, 'source> {
    boards: Vec<CandidateBoard<'read, 'source>>,
    groups: Groups<usize>,
}

fn candidates<'read, 'source>(
    boards: &'read [MissionBoard<'source>],
    summaries: &[ContractSummary<'_>],
    cancel: Option<&CancelToken>,
) -> Result<Candidates<'read, 'source>, CatalogError> {
    let mut groups = Groups::default();
    for (index, row) in summaries.iter().enumerate() {
        checkpoint(cancel)?;
        groups.insert(row, index);
    }
    let mut selected = Vec::with_capacity(boards.len());
    for board in boards {
        checkpoint(cancel)?;
        selected.push(CandidateBoard {
            board,
            selection: groups.select(board),
        });
    }
    Ok(Candidates {
        boards: selected,
        groups,
    })
}

fn snapshot<'read, 'source>(
    boards: &'read MissionBoardSnapshot<'source>,
    summaries: &'read ContractSummaries<'source>,
    cancel: Option<&CancelToken>,
) -> Result<BoardCandidateSnapshot<'read, 'source>, CatalogError> {
    let Candidates {
        boards: selected,
        mut groups,
    } = candidates(boards.rows(), &summaries.rows, cancel)?;
    Ok(BoardCandidateSnapshot {
        version: 1,
        build: summaries.build.as_ref().map(Into::into),
        boards: selected,
        summaries: &summaries.rows,
        item_rewards: &summaries.item_rewards,
        career: groups.ordered_career(),
        notice: groups.notice,
        unassigned_career: groups.unassigned,
        location_queries: &summaries.location_queries,
        local_generators: &summaries.local_generators,
        location_sets: &summaries.location_sets,
        public_names: &summaries.public_names,
        game_texts: &summaries.game_texts,
        requested_languages: summaries
            .requested_languages
            .iter()
            .copied()
            .map(Language::code)
            .collect(),
        available_languages: summaries
            .available_languages
            .iter()
            .copied()
            .map(Language::code)
            .collect(),
        localization_notes: summaries
            .localization_notes
            .iter()
            .map(Into::into)
            .collect(),
        coverage: CandidateCoverage::new(boards, summaries),
    })
}

/// Supplies selected board providers and all canonical summaries from one archive.
///
/// # Errors
/// Returns query, archive-change or cancellation errors.
pub fn with_board_candidates<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(BoardCandidateSnapshot<'_, '_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_board_candidates(selection, cancel, inspect)
}

/// Supplies board candidates using an already decoded entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch.
pub fn with_board_candidates_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(BoardCandidateSnapshot<'_, '_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_board_candidates(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies board candidates for selected physical board owners.
    ///
    /// # Errors
    /// Returns query, archive-change or cancellation errors.
    pub fn with_board_candidates<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(BoardCandidateSnapshot<'_, '_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_board_candidates(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies static board candidates before runtime and player-specific checks.
    /// Publish consumer output only after the outer archive check succeeds.
    ///
    /// # Errors
    /// Returns query, archive-change or cancellation errors.
    pub fn with_board_candidates<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(BoardCandidateSnapshot<'_, '_>) -> T,
    ) -> Result<T, CatalogError> {
        self.with_mission_boards(selection, cancel, |boards| {
            self.with_contract_summaries(CatalogRecordSelection::All, cancel, |summaries| {
                snapshot(&boards, &summaries, cancel).map(inspect)
            })?
        })?
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies static candidates with zero-based links into the same response's summaries.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_board_candidates<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(BoardCandidateValues<'_, '_>) -> T,
    ) -> Result<T, CatalogError> {
        self.with_mission_boards(selection, cancel, |boards| {
            self.with_contract_summaries(CatalogRecordSelection::All, cancel, |summaries| {
                let Candidates {
                    boards: selected,
                    mut groups,
                } = candidates(&boards.rows, &summaries.rows, cancel)?;
                Ok(inspect(BoardCandidateValues {
                    boards: selected,
                    board_availability: boards.availability,
                    board_selection: boards.selection,
                    summaries,
                    career: groups.ordered_career(),
                    notice: groups.notice,
                    unassigned_career: groups.unassigned,
                    evidence: EvidenceStatus::Unassessed,
                }))
            })?
        })?
    }
}
