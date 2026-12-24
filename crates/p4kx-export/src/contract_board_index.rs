// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::Guid;
use serde::Serialize;

use super::{ContractSummaries, ContractSummary, ContractSummaryValues};
use crate::catalog_queries::equipment::mission_boards::{BoardDetails, MissionBoard};
use crate::guid_text::CatalogGuid;

type Rows<'read, 'source> = &'read [&'read ContractSummary<'source>];

/// An index over the explicit board type and handler faction of selected summaries.
#[derive(Debug, Default)]
pub struct ContractBoardIndex<'read, 'source>(Groups<&'read ContractSummary<'source>>);

/// Static candidates in summary order, before rank, location and server checks.
#[derive(Debug)]
#[non_exhaustive]
pub enum BoardCandidates<'read, 'source> {
    /// Notice handlers have no faction tab filter.
    Notice(Rows<'read, 'source>),
    /// One result per original faction slot, including repetitions.
    /// A missing GUID gives None. A known GUID without candidates gives an empty slice.
    Career(Vec<Option<Rows<'read, 'source>>>),
}

/// The shared candidate list selected by a physical board.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub enum BoardSelection {
    /// Use the shared notice list.
    Notice,
    /// Preserve the original faction slot order, including null and repeated slots.
    Career {
        /// Zero-based positions in the shared career list, absent for a missing faction GUID.
        tabs: Vec<Option<usize>>,
    },
}

/// One faction and its static Career candidates.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CareerCandidates<T> {
    /// Explicit handler faction or original board faction reference.
    pub faction: CatalogGuid,
    /// Matches in canonical summary order.
    pub rows: Vec<T>,
}

#[derive(Debug)]
pub(super) struct Groups<T> {
    pub(super) notice: Vec<T>,
    pub(super) career: HashMap<Guid, (usize, Vec<T>)>,
    pub(super) unassigned: Vec<T>,
}

impl<T> Default for Groups<T> {
    fn default() -> Self {
        Self {
            notice: Vec::new(),
            career: HashMap::new(),
            unassigned: Vec::new(),
        }
    }
}

impl<T> Groups<T> {
    fn faction(&mut self, guid: Guid) -> &mut (usize, Vec<T>) {
        let position = self.career.len();
        self.career
            .entry(guid)
            .or_insert_with(|| (position, Vec::new()))
    }

    pub(super) fn ordered_career(&mut self) -> Vec<CareerCandidates<T>> {
        let mut groups: Vec<_> = self.career.drain().collect();
        groups.sort_unstable_by_key(|(_, (position, _))| *position);
        groups
            .into_iter()
            .map(|(guid, (_, rows))| CareerCandidates {
                faction: CatalogGuid(guid),
                rows,
            })
            .collect()
    }

    pub(super) fn insert(&mut self, row: &ContractSummary<'_>, value: T) {
        match row.mission_board_availability {
            Some("Notice") => self.notice.push(value),
            Some("Career") => match &row.faction {
                Some(faction) => {
                    self.faction(faction.guid.get()).1.push(value);
                }
                None => self.unassigned.push(value),
            },
            _ => {}
        }
    }

    pub(super) fn select(&mut self, board: &MissionBoard<'_>) -> Option<BoardSelection> {
        match targets(board, |guid| self.faction(guid).0)? {
            Targets::Notice => Some(BoardSelection::Notice),
            Targets::Career(tabs) => Some(BoardSelection::Career { tabs }),
        }
    }
}

enum Targets<T> {
    Notice,
    Career(Vec<Option<T>>),
}

fn targets<T>(board: &MissionBoard<'_>, mut lookup: impl FnMut(Guid) -> T) -> Option<Targets<T>> {
    match board.board_type().value()?.details() {
        BoardDetails::Notice => Some(Targets::Notice),
        BoardDetails::Career { factions, .. } => Some(Targets::Career(
            factions
                .value()?
                .iter()
                .map(|slot| {
                    let guid = *slot.value()?.guid().value()?;
                    Some(lookup(guid))
                })
                .collect(),
        )),
        BoardDetails::Base | BoardDetails::Authored => None,
    }
}

impl<'source> ContractSummaries<'source> {
    /// Groups rows by their declared board availability and explicit handler faction.
    #[must_use]
    pub fn board_index(&self) -> ContractBoardIndex<'_, 'source> {
        ContractBoardIndex::for_rows(&self.rows)
    }
}

impl<'source> ContractSummaryValues<'source> {
    /// Groups rows by their declared board availability and explicit handler faction.
    #[must_use]
    pub fn board_index(&self) -> ContractBoardIndex<'_, 'source> {
        ContractBoardIndex::for_rows(&self.rows)
    }
}

impl<'read, 'source> ContractBoardIndex<'read, 'source> {
    fn for_rows(rows: &'read [ContractSummary<'source>]) -> Self {
        let mut index = Self::default();
        for row in rows {
            index.0.insert(row, row);
        }
        index
    }
}

impl<'source> ContractBoardIndex<'_, 'source> {
    /// Returns Career rows with no handler faction link, in summary order.
    #[must_use]
    pub fn unassigned_career(&self) -> Rows<'_, 'source> {
        &self.0.unassigned
    }

    /// Matches a board from the same Archive by declared type and faction GUID only.
    /// An unavailable faction list or unsupported board type gives None.
    #[must_use]
    pub fn candidates(&self, board: &MissionBoard<'_>) -> Option<BoardCandidates<'_, 'source>> {
        let targets = targets(board, |guid| -> Rows<'_, 'source> {
            match self.0.career.get(&guid) {
                Some((_, rows)) => rows,
                None => &[],
            }
        })?;
        match targets {
            Targets::Notice => Some(BoardCandidates::Notice(&self.0.notice)),
            Targets::Career(slots) => Some(BoardCandidates::Career(slots)),
        }
    }
}
