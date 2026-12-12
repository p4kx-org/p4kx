// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{TestResult, full_rows, verify_summary};
use crate::catalog_contracts_facts::SUB;
use crate::facts_fixture;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractSummaries,
    ContractSummary,
};
use p4kx_extraction::{Archive, FieldPath, Guid};
use serde_json::json;

#[test]
fn summaries_preserve_stated_run_terms_and_release_flags() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        facts_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let expected = parsed.with_contracts(CatalogRecordSelection::All, None, |snapshot| {
        full_rows(&snapshot)
    })??;
    parsed.with_contract_summaries(CatalogRecordSelection::All, None, |summary| {
        verify_summary(&summary, &expected)?;
        let terms = summary
            .rows
            .iter()
            .find(|row| row.buy_in_amount.value() == Some(&1500))
            .ok_or("stated contract buy-in")?;
        assert_eq!(
            terms.can_reaccept_after_abandoning.value.value(),
            Some(&true),
            "the authored positive reacceptance value survives"
        );
        assert_eq!(
            terms.can_reaccept_after_failing.value.value(),
            Some(&false),
            "explicit false is distinct from an absent reacceptance value"
        );
        assert_eq!(
            terms.mission_board_availability,
            Some("Career"),
            "board kind"
        );
        assert_eq!(
            terms.local_generator_scope,
            Some("Sector"),
            "independent local scope"
        );
        verify_local(&summary, terms)?;
        assert_eq!(
            terms.template_pre_show_objectives,
            Some(true),
            "preview comes from the template"
        );
        assert_eq!(
            terms.has_calculated_reward_on_success,
            Some(true),
            "calculated success payout"
        );
        assert!(
            !summary.board_index().unassigned_career().is_empty(),
            "a missing faction cannot select a tab"
        );
        verify_outcomes(&summary)?;
        verify_release_flags(&summary)
    })??;
    Ok(())
}

fn verify_outcomes(summary: &ContractSummaries<'_>) -> TestResult {
    for (name, expected) in [("FailsOnly", Some(false)), ("Intro", None)] {
        let row = summary
            .rows
            .iter()
            .find(|row| row.debug_name == Some(name))
            .ok_or("result case")?;
        assert_eq!(
            row.has_calculated_reward_on_success, expected,
            "{name} uses the first outcome"
        );
    }
    Ok(())
}

fn verify_markers(terms: &ContractSummary<'_>) -> TestResult {
    for path in [
        "/handlerIndex",
        "/templatePreShowObjectives",
        "/hasCalculatedRewardOnSuccess",
        "/handlerNotForRelease",
        "/handlerWorkInProgress",
        "/missionBoardAvailability",
        "/localGeneratorScope",
    ] {
        let origin = terms
            .field_origins
            .get(&FieldPath::parse(path)?)
            .ok_or(path)?;
        assert_eq!(
            json!(origin),
            json!({"containsEncryptedSource": true}),
            "compact marker at {path}"
        );
    }
    Ok(())
}

fn verify_local(summary: &ContractSummaries<'_>, terms: &ContractSummary<'_>) -> TestResult {
    assert_eq!(terms.handler_index, 0, "first handler slot");
    let [local] = summary.local_generators.as_slice() else {
        return Err("expected one shared handler configuration".into());
    };
    assert!(
        std::ptr::eq(
            local,
            summary.local_generator(terms).ok_or("linked handler")?
        ),
        "the lookup borrows the shared declaration"
    );
    assert_eq!(local.record_index(), terms.source_record_index, "record");
    assert_eq!(local.handler_index(), terms.handler_index, "slot");
    assert_eq!(
        json!(local.handler_index_origin()),
        json!(
            terms
                .field_origins
                .get(&FieldPath::parse("/handlerIndex")?)
                .ok_or("index marker")?
        ),
        "shared Handler selection"
    );
    verify_markers(terms)?;
    assert_eq!(
        local.handler().value_index(),
        terms.source_handler.value_index(),
        "occurrence"
    );
    assert_eq!(
        local
            .scope()
            .and_then(p4kx_extraction::SourcedValue::value)
            .copied(),
        terms.local_generator_scope,
        "scope"
    );
    assert_eq!(
        local
            .mission_board_availability()
            .and_then(p4kx_extraction::SourcedValue::value)
            .copied(),
        terms.mission_board_availability,
        "board"
    );
    Ok(())
}

fn verify_release_flags(summary: &ContractSummaries<'_>) -> TestResult {
    let cases = [
        ("Bare", None, Some(true), Some(false)),
        ("Overridden", None, Some(false), Some(true)),
        ("Overridden", Some(SUB), Some(false), Some(true)),
        ("Stripped", None, None, None),
    ];
    for (name, sub_contract, not_for_release, work_in_progress) in cases {
        let sub_contract_guid = sub_contract.map(str::parse::<Guid>).transpose()?;
        let row = summary
            .rows
            .iter()
            .find(|row| {
                row.debug_name == Some(name)
                    && row.sub_contract_guid.value().map(|guid| guid.get()) == sub_contract_guid
            })
            .ok_or_else(|| format!("summary row for {name}, sub-contract {sub_contract:?}"))?;
        let flags = if name == "Stripped" {
            assert!(
                summary.local_generator(row).is_none(),
                "a bare handler has no local configuration"
            );
            assert_eq!(row.handler_index, 2, "the null slot still counts");
            assert_eq!(row.template_pre_show_objectives, None, "no template");
            assert_eq!(
                row.has_calculated_reward_on_success, None,
                "no result block"
            );
            (None, None)
        } else {
            (Some(true), Some(false))
        };
        let value = serde_json::to_value(row)?;
        assert_eq!(
            value.get("handlerNotForRelease"),
            Some(&json!(flags.0)),
            "independent handler release flag"
        );
        assert_eq!(
            value.get("handlerWorkInProgress"),
            Some(&json!(flags.1)),
            "independent handler development flag"
        );
        assert_eq!(
            row.not_for_release, not_for_release,
            "{name} uses the parent contract's notForRelease"
        );
        assert_eq!(
            row.work_in_progress, work_in_progress,
            "{name} uses the parent contract's workInProgress"
        );
    }
    Ok(())
}
