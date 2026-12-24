// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::error::Error;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractSnapshot,
    ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, CancelToken};
use serde_json::Value;

use super::{TestResult, full_rows, verify_summary};
use crate::spawns_fixture;

fn referenced_pools(snapshot: &ContractSnapshot<'_>) -> serde_json::Result<Value> {
    let linked: BTreeSet<_> = snapshot
        .rows
        .iter()
        .flat_map(|row| row.base.ship_spawns.iter().map(|link| link.pool_guid.get()))
        .collect();
    let pools: Vec<_> = snapshot
        .ship_spawns
        .iter()
        .filter(|pool| linked.contains(&pool.guid.get()))
        .collect();
    assert_eq!(
        pools.len(),
        linked.len(),
        "a single pool per referenced identity"
    );
    assert!(
        !pools.is_empty(),
        "the selected contracts retain Ship links"
    );
    assert!(
        pools.len() < snapshot.ship_spawns.len(),
        "overridden pools are excluded"
    );
    serde_json::to_value(pools)
}

#[test]
fn compact_encounters_follow_final_contract_and_subcontract_rows() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        spawns_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let (rows, pools, links) = parsed.with_contracts(all, None, |details| {
        let links = details
            .rows
            .iter()
            .map(|row| serde_json::to_value(&row.base.ship_spawns))
            .collect::<serde_json::Result<Vec<_>>>()?;
        Ok::<_, Box<dyn Error>>((full_rows(&details)?, referenced_pools(&details)?, links))
    })??;
    parsed.with_contract_summaries_and_ship_spawns(all, None, |view| -> TestResult {
        verify_summary(view.summaries(), &rows)?;
        assert_eq!(
            serde_json::to_value(view.ship_spawns())?,
            pools,
            "ordered options and groups"
        );
        assert_eq!(view.rows().len(), links.len(), "one link slice per summary");
        for ((_, actual), expected) in view.rows().zip(&links) {
            assert_eq!(
                &serde_json::to_value(actual)?,
                expected,
                "winning layer and link order"
            );
        }
        Ok(())
    })??;
    let values = parsed.values_only();
    values.with_contract_summaries_and_ship_spawns(all, None, |view| -> TestResult {
        assert_eq!(serde_json::to_value(view.ship_spawns())?, pools);
        assert_eq!(view.rows().len(), links.len());
        for ((row, actual), expected) in view.rows().zip(links) {
            assert_eq!(
                row.guid.origin().evidence_mode(),
                p4kx_extraction::EvidenceMode::ValuesOnly
            );
            assert_eq!(serde_json::to_value(actual)?, expected);
        }
        Ok(())
    })??;
    check_missing_and_cancelled(&parsed)
}

fn check_missing_and_cancelled(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let all = CatalogRecordSelection::All;
    let absent = CatalogRecordSelection::RecordIndex(u32::MAX);
    parsed.with_contract_summaries_and_ship_spawns(absent, None, |view| {
        assert_eq!(view.rows().len(), 0, "no replacement owner");
        assert!(view.ship_spawns().is_empty(), "no unrelated pools");
    })?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut called = false;
    let result =
        parsed.with_contract_summaries_and_ship_spawns(all, Some(&cancel), |_| called = true);
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "checked cancellation"
    );
    assert!(!called, "cancelled queries cannot deliver a snapshot");
    let result = parsed
        .values_only()
        .with_contract_summaries_and_ship_spawns(all, Some(&cancel), |_| called = true);
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "values-only cancellation"
    );
    assert!(
        !called,
        "a cancelled values-only query cannot supply a view"
    );
    Ok(())
}

#[test]
fn a_shadowed_physical_candidate_cannot_publish_encounters() -> TestResult {
    use crate::commodity_v3_fixture::{self, DcbOrigin};

    let database = spawns_fixture::database().record(spawns_fixture::generator_query::generator());
    let (_folder, archive) = commodity_v3_fixture::open(&database, DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let (loser, winner) = parsed
        .with_contract_summaries(CatalogRecordSelection::All, None, |summary| {
            summary
                .coverage
                .shadowed_candidates
                .first()
                .map(|row| (row.selected_record_index, row.winner_record_index))
        })?
        .ok_or("competing Ship encounter generators")?;
    let root = CatalogRecordSelection::RecordIndex(loser);
    parsed
        .values_only()
        .with_contract_summaries_and_ship_spawns(root, None, |view| -> TestResult {
            let [shadowed] = view.summaries().selection.shadowed_candidates.as_slice() else {
                return Err("one losing physical owner in the unassessed query".into());
            };
            assert_eq!(shadowed.selected_record_index, loser);
            assert_eq!(shadowed.winner_record_index, winner);
            assert_eq!(view.rows().len(), 0);
            assert_eq!(view.ship_spawns().len(), 0);
            Ok(())
        })??;
    parsed.with_contracts(root, None, |details| {
        assert!(
            !details.ship_spawns.is_empty(),
            "the detailed projection contains pools"
        );
        assert!(details.rows.is_empty(), "the selected parent lost globally");
    })?;
    let coverage =
        parsed.with_contract_summaries(root, None, |summary| format!("{:?}", summary.coverage))?;
    parsed.with_contract_summaries_and_ship_spawns(root, None, |view| -> TestResult {
        let summary = view.summaries();
        assert_eq!(
            format!("{:?}", summary.coverage),
            coverage,
            "coverage and diagnostics"
        );
        let [shadowed] = summary.coverage.shadowed_candidates.as_slice() else {
            return Err("one losing physical owner".into());
        };
        assert_eq!(shadowed.selected_record_index, loser);
        assert_eq!(shadowed.winner_record_index, winner);
        assert_eq!(view.rows().len(), 0, "no losing links");
        assert!(view.ship_spawns().is_empty());
        Ok(())
    })?
}
