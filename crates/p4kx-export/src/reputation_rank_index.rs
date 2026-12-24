// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Guid;

use super::{ReputationSnapshot, ReputationValues};
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_queries::{
    FactionReputationDefinition, ScopeDefinition, StandingDefinition, StandingRequirement,
};
use crate::guid_text::CatalogGuid;

/// Candidates for one optional GUID within the selected reputation rows.
///
/// Check the family's selection, availability and coverage before generalizing a result.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub enum ReputationMatch<'index, Row> {
    /// The input contains no GUID.
    Unspecified,
    /// The query did not request this family.
    NotRequested,
    /// No selected row has the requested GUID.
    NoMatch,
    /// Exactly one selected row has the requested GUID.
    Single(&'index Row),
    /// Multiple physical rows share the GUID, in snapshot order.
    Multiple(&'index [&'index Row]),
}

/// One original prerequisite and its independent GUID matches in a reputation snapshot.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct StandingRequirementMatch<'index, 'source> {
    /// The original layer, exclusion flag and optional references.
    pub requirement: &'index StandingRequirement,
    /// Candidates for the faction reputation.
    pub faction: ReputationMatch<'index, FactionReputationDefinition<'source>>,
    /// Candidates for the reputation scope.
    pub scope: ReputationMatch<'index, ScopeDefinition<'source>>,
    /// Candidates for the lower standing bound.
    pub minimum: ReputationMatch<'index, StandingDefinition<'source>>,
    /// Candidates for the upper standing bound.
    pub maximum: ReputationMatch<'index, StandingDefinition<'source>>,
}

/// A borrowed GUID index over selected factions, scopes and standings.
#[derive(Debug)]
pub struct ReputationRankIndex<'snapshot, 'source> {
    factions: Family<'snapshot, FactionReputationDefinition<'source>>,
    scopes: Family<'snapshot, ScopeDefinition<'source>>,
    standings: Family<'snapshot, StandingDefinition<'source>>,
}

impl<'source> ReputationSnapshot<'source> {
    /// Indexes references to selected rows for repeated lookups without further Archive reads.
    #[must_use]
    pub fn rank_index(&self) -> ReputationRankIndex<'_, 'source> {
        ReputationRankIndex::new(
            self.faction_reputations
                .as_ref()
                .map(|family| family.rows.as_slice()),
            self.scopes.as_ref().map(|family| family.rows.as_slice()),
            self.standings.as_ref().map(|family| family.rows.as_slice()),
        )
    }
}

impl<'source> ReputationValues<'source> {
    /// Indexes references to selected rows for repeated lookups without further Archive reads.
    #[must_use]
    pub fn rank_index(&self) -> ReputationRankIndex<'_, 'source> {
        ReputationRankIndex::new(
            self.faction_reputations
                .as_ref()
                .map(|family| family.rows.as_slice()),
            self.scopes.as_ref().map(|family| family.rows.as_slice()),
            self.standings.as_ref().map(|family| family.rows.as_slice()),
        )
    }
}

impl<'snapshot, 'source> ReputationRankIndex<'snapshot, 'source> {
    fn new(
        factions: Option<&'snapshot [FactionReputationDefinition<'source>]>,
        scopes: Option<&'snapshot [ScopeDefinition<'source>]>,
        standings: Option<&'snapshot [StandingDefinition<'source>]>,
    ) -> Self {
        Self {
            factions: Family::new(factions, |row| guid(row.source())),
            scopes: Family::new(scopes, |row| guid(row.source())),
            standings: Family::new(standings, |row| guid(row.source())),
        }
    }
}

impl<'source> ReputationRankIndex<'_, 'source> {
    /// Matches a prerequisite from the same Archive without evaluating scope membership or eligibility.
    pub fn requirement<'index>(
        &'index self,
        requirement: &'index StandingRequirement,
    ) -> StandingRequirementMatch<'index, 'source> {
        StandingRequirementMatch {
            requirement,
            faction: self.faction(requirement.faction_reputation_guid),
            scope: self.scope(requirement.scope_guid),
            minimum: self.standing(requirement.min_standing_guid),
            maximum: self.standing(requirement.max_standing_guid),
        }
    }

    /// Looks up a faction reputation, including the recipient of a reputation gain.
    pub fn faction(
        &self,
        guid: Option<CatalogGuid>,
    ) -> ReputationMatch<'_, FactionReputationDefinition<'source>> {
        self.factions.lookup(guid)
    }

    /// Looks up a reputation scope independently of any standing bounds.
    pub fn scope(
        &self,
        guid: Option<CatalogGuid>,
    ) -> ReputationMatch<'_, ScopeDefinition<'source>> {
        self.scopes.lookup(guid)
    }

    /// Looks up an optional standing GUID, including a parent contract's own bounds.
    pub fn standing(
        &self,
        guid: Option<CatalogGuid>,
    ) -> ReputationMatch<'_, StandingDefinition<'source>> {
        self.standings.lookup(guid)
    }
}

fn guid(header: &CanonicalRecordHeader<'_>) -> Option<Guid> {
    header.guid.value().copied().map(CatalogGuid::get)
}

#[derive(Debug)]
struct Family<'snapshot, Row> {
    rows: Option<Vec<&'snapshot Row>>,
    key: fn(&Row) -> Option<Guid>,
}

impl<'snapshot, Row> Family<'snapshot, Row> {
    fn new(family: Option<&'snapshot [Row]>, key: fn(&Row) -> Option<Guid>) -> Self {
        let rows = family.map(|family| {
            // Stored GUID order differs from displayed GUID order. Preserve physical aliases.
            let mut rows: Vec<_> = family.iter().collect();
            rows.sort_by_key(|row| key(row));
            rows
        });
        Self { rows, key }
    }

    fn lookup(&self, guid: Option<CatalogGuid>) -> ReputationMatch<'_, Row> {
        let Some(guid) = guid else {
            return ReputationMatch::Unspecified;
        };
        let Some(rows) = &self.rows else {
            return ReputationMatch::NotRequested;
        };
        let target = Some(guid.get());
        let start = rows.partition_point(|row| (self.key)(row) < target);
        let (_, tail) = rows.split_at(start);
        let count = tail.partition_point(|row| (self.key)(row) == target);
        match tail.split_at(count).0 {
            [] => ReputationMatch::NoMatch,
            [row] => ReputationMatch::Single(row),
            matches => ReputationMatch::Multiple(matches),
        }
    }
}
