// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::ptr;

use p4kx_export::catalog_queries::{
    CatalogGuid, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ReputationMatch, ReputationRows, ReputationSelection,
};
use p4kx_extraction::Guid;

use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification as report;

#[test]
#[ignore = "installed Archive: compare requirement matches with the original selected families"]
fn installed_contract_rank_matches() -> TestResult {
    equipment_input::with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let contracts =
            parsed.with_contract_summaries(CatalogRecordSelection::All, None, |snapshot| {
                snapshot
                    .rows
                    .into_iter()
                    .map(|row| {
                        (
                            row.min_standing_guid,
                            row.max_standing_guid,
                            row.standing_requirements,
                        )
                    })
                    .collect::<Vec<_>>()
            })?;
        parsed.with_reputation(
            ReputationSelection::contract_requirements(),
            None,
            |snapshot| {
                let ranks = snapshot.rank_index();
                let factions = original(snapshot.faction_reputations.as_ref(), |row| {
                    row.source().guid().into_value()
                })?;
                let scopes = original(snapshot.scopes.as_ref(), |row| {
                    row.source().guid().into_value()
                })?;
                let standings = original(snapshot.standings.as_ref(), |row| {
                    row.source().guid().into_value()
                })?;
                let mut count = Counts::default();
                for (minimum, maximum, requirements) in &contracts {
                    for guid in [*minimum, *maximum] {
                        count.check(&standings, guid, ranks.standing(guid))?;
                    }
                    for term in requirements {
                        let matched = ranks.requirement(term);
                        count.check(&factions, term.faction_reputation_guid, matched.faction)?;
                        count.check(&scopes, term.scope_guid, matched.scope)?;
                        count.check(&standings, term.min_standing_guid, matched.minimum)?;
                        count.check(&standings, term.max_standing_guid, matched.maximum)?;
                    }
                }
                if count.resolved == 0 {
                    return Err("expected at least one resolved rank reference".into());
                }
                report::print_line(&format!(
                    "Contract rank index: contracts={} {count:?}",
                    contracts.len()
                ));
                Ok(())
            },
        )?
    })
}

fn original<Row>(
    family: Option<&ReputationRows<Row>>,
    key: impl Fn(&Row) -> Option<Guid>,
) -> TestResult<BTreeMap<Guid, Vec<&Row>>> {
    let mut expected = BTreeMap::<Guid, Vec<&Row>>::new();
    for row in &family.ok_or("missing rank family")?.rows {
        expected
            .entry(key(row).ok_or("missing rank identity")?)
            .or_default()
            .push(row);
    }
    Ok(expected)
}

#[derive(Default, Debug)]
struct Counts {
    resolved: usize,
    ambiguous: usize,
    missing: usize,
}

impl Counts {
    fn check<Row>(
        &mut self,
        original: &BTreeMap<Guid, Vec<&Row>>,
        key: Option<CatalogGuid>,
        actual: ReputationMatch<'_, Row>,
    ) -> TestResult {
        let Some(key) = key else {
            if matches!(actual, ReputationMatch::Unspecified) {
                return Ok(());
            }
            return Err("unstated rank has a match".into());
        };
        match (original.get(&key.get()).map(Vec::as_slice), actual) {
            (None, ReputationMatch::NoMatch) => self.missing += 1,
            (Some([one]), ReputationMatch::Single(hit)) if ptr::eq(*one, hit) => self.resolved += 1,
            (Some(rows), ReputationMatch::Multiple(hits))
                if rows.len() > 1
                    && rows.len() == hits.len()
                    && rows
                        .iter()
                        .zip(hits)
                        .all(|(left, right)| ptr::eq(*left, *right)) =>
            {
                self.ambiguous += 1;
            }
            _ => return Err("indexed rank differs from original physical rows".into()),
        }
        Ok(())
    }
}
