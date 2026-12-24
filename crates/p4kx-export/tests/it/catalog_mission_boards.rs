// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::{Filter, build_catalog};
use serde_json::{Value, json};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult, at, guid};

#[path = "mission_board_fixture.rs"]
mod fixture;

const BOARDS: &str = "/configurations/missionBoards/rows";

#[test]
fn mission_board_owners_outside_items_preserve_original_component_slots() -> TestResult {
    let catalog = export(DcbOrigin::Encrypted, None)?;
    let rows = at(&catalog, BOARDS)?.as_array().ok_or("board rows")?;
    assert_eq!(
        rows.len(),
        5,
        "every authored provider at the selected owner"
    );
    for (row, (ordinal, capacity)) in rows
        .iter()
        .zip([(1, 25), (2, 40), (4, 0), (5, 60), (6, 10)])
    {
        assert_eq!(
            at(row, "/owner/ownerGuid/value")?,
            &json!(guid(fixture::OWNER))
        );
        assert_eq!(at(row, "/owner/componentOrdinal/value")?, ordinal);
        assert_eq!(
            at(row, "/owner/componentOrdinal/containsEncryptedSource")?,
            true
        );
        crate::health_origin_assertions::present(
            row,
            "visibleContracts",
            &json!(capacity),
            Some(true),
        )?;
    }
    let career = at(&catalog, &format!("{BOARDS}/0/boardType/value/details"))?;
    assert_eq!(at(career, "/type")?, "career");
    assert_eq!(
        at(career, "/guildFactionReputation/value/guid/value")?,
        &json!(guid(fixture::SECOND)),
    );
    let first = at(career, "/factions/value/0")?;
    let repeated = at(career, "/factions/value/3")?;
    assert_eq!(
        at(first, "/value/guid/value")?,
        &json!(guid(fixture::FIRST))
    );
    assert_eq!(
        at(repeated, "/value/guid/value")?,
        at(first, "/value/guid/value")?
    );
    assert_eq!(at(first, "/containsEncryptedSource")?, true);
    assert_eq!(at(career, "/factions/value/1/state")?, "null");
    assert_eq!(at(career, "/factions/value/2/value/status")?, "dangling");
    verify_other_board_types(&catalog)?;
    let validator = jsonschema::validator_for(&p4kx_export::catalog_schema())?;
    if let Err(error) = validator.validate(&catalog) {
        return Err(format!("{}: {}", error.instance_path(), error).into());
    }
    crate::commodity_v3_source_inventory::reference_closure(&catalog)
}

fn verify_other_board_types(catalog: &Value) -> TestResult {
    for (index, expected) in [(1, "notice"), (2, "authored"), (4, "base")] {
        assert_eq!(
            at(
                catalog,
                &format!("{BOARDS}/{index}/boardType/value/details/type")
            )?,
            expected,
            "the authored board variant remains distinguishable"
        );
    }
    assert_eq!(
        at(catalog, &format!("{BOARDS}/3/boardType/state"))?,
        "null",
        "the empty board pointer remains present as null"
    );
    Ok(())
}

#[test]
fn mission_board_owner_filter_keeps_the_independent_table_availability() -> TestResult {
    let filter = Filter::new("*/factionreputation/*");
    let catalog = export(DcbOrigin::Plain, Some(&filter))?;
    assert_eq!(
        at(&catalog, "/configurations/missionBoards/availability")?,
        "available"
    );
    assert_eq!(
        at(&catalog, BOARDS)?,
        &json!([]),
        "the owner is outside the filter"
    );
    Ok(())
}

#[test]
fn a_board_provider_can_share_its_physical_owner_with_a_selected_item() -> TestResult {
    let (_folder, archive) = common::open(&fixture::shared_item_database(), DcbOrigin::Encrypted)?;
    let mut options = common::options();
    options.publication_mode = p4kx_export::CatalogPublicationMode::DiagnosticPartial;
    let built = build_catalog(&archive, options.with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let items = at(&catalog, "/items")?
        .as_array()
        .ok_or("published item rows")?;
    let boards = at(&catalog, BOARDS)?
        .as_array()
        .ok_or("published board rows")?;
    assert_eq!(items.len(), 1, "the entity also exports as an item");
    assert_eq!(
        boards.len(),
        5,
        "the same entity's board components all survive"
    );
    for board in boards {
        assert_eq!(at(board, "/visibleContracts/state")?, "absent");
    }
    assert!(
        at(
            boards.first().ok_or("first board")?,
            "/owner/ownerGuid/value"
        )? == at(items.first().ok_or("first item")?, "/guid/value")?,
        "the item and board refer to the same original owner"
    );
    Ok(())
}

#[test]
fn board_candidates_follow_original_faction_slots_and_keep_unknowns() -> TestResult {
    use p4kx_export::catalog_queries::{
        BoardCandidates, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    };
    let data = crate::facts_fixture::add_contracts(
        fixture::database(),
        p4kx_testkit::TestValue::Reference(fixture::FIRST),
    );
    let (_folder, archive) = common::open(&data, DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    parsed.with_contract_summaries(all, None, |summary| -> TestResult {
        let index = summary.board_index();
        assert!(index.unassigned_career().is_empty());
        parsed.with_mission_boards(all, None, |boards| -> TestResult {
            let [career, notice, rest @ ..] = boards.rows() else {
                return Err("expected career and notice boards".into());
            };
            let Some(BoardCandidates::Career(slots)) = index.candidates(career) else {
                return Err("expected Career tabs".into());
            };
            let [Some(first), None, Some([]), Some(repeated)] = slots.as_slice() else {
                return Err("expected matched, unknown, empty and repeated tabs".into());
            };
            assert!(!first.is_empty());
            assert!(
                first
                    .iter()
                    .all(|row| row.local_generator_scope == Some("Sector"))
            );
            assert!(std::ptr::eq(*first, *repeated));
            assert!(matches!(
                index.candidates(notice),
                Some(BoardCandidates::Notice([]))
            ));
            assert!(rest.iter().all(|board| index.candidates(board).is_none()));
            Ok(())
        })?
    })?
}

#[test]
fn combined_board_candidates_preserve_markers_and_share_summary_indices() -> TestResult {
    use p4kx_export::catalog_queries::{
        CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    };
    let data = crate::facts_fixture::add_contracts(
        fixture::database(),
        p4kx_testkit::TestValue::Reference(fixture::FIRST),
    );
    let (_folder, archive) = common::open(&data, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let expected =
        parsed.with_contract_summaries(all, None, |rows| serde_json::to_value(rows.rows))??;
    let payload = parsed.with_board_candidates(all, None, |snapshot| -> TestResult<Value> {
        check_tabs(&snapshot)?;
        check_candidate_values(&parsed, &snapshot)?;
        Ok(serde_json::to_value(snapshot)?)
    })??;
    assert_eq!(
        payload["summaries"], expected,
        "the shared summary table is lossless"
    );
    let owner = at(&payload, "/boards/0/board/owner/ownerGuid")?;
    assert_eq!(at(owner, "/containsEncryptedSource")?, true);
    assert!(
        owner.get("sourceUsesRefs").is_none(),
        "the combined response retains only markers"
    );
    let capacity = at(&payload, "/boards/1/board/visibleContracts")?;
    assert_eq!(at(capacity, "/value")?, 40);
    assert_eq!(at(capacity, "/containsEncryptedSource")?, true);
    assert!(capacity.get("sourceUsesRefs").is_none());
    check_local_links(&payload)?;
    let missing = CatalogRecordSelection::RecordIndex(u32::MAX);
    parsed
        .values_only()
        .with_board_candidates(missing, None, |values| {
            assert!(values.boards.is_empty(), "missing board selection");
            assert!(
                !values.summaries.rows.is_empty(),
                "independent summary selection"
            );
        })?;
    parsed.with_board_candidates(missing, None, |snapshot| {
        assert!(
            snapshot.boards.is_empty(),
            "a missing board cannot broaden the selection"
        );
        assert!(
            !snapshot.summaries.is_empty(),
            "board selection leaves the shared table intact"
        );
    })?;
    Ok(())
}

fn check_tabs(
    snapshot: &p4kx_export::catalog_queries::BoardCandidateSnapshot<'_, '_>,
) -> TestResult {
    use p4kx_export::catalog_queries::BoardSelection;
    let [career, notice, rest @ ..] = snapshot.boards.as_slice() else {
        return Err("expected career and notice boards".into());
    };
    let Some(BoardSelection::Career { tabs }) = &career.selection else {
        return Err("expected career tabs".into());
    };
    let [Some(first), None, Some(empty), Some(repeated)] = tabs.as_slice() else {
        return Err("expected four ordered tabs with one unknown faction".into());
    };
    assert_eq!(first, repeated, "repeated tabs share one group");
    assert!(
        snapshot
            .career
            .get(*empty)
            .ok_or("dangling faction group")?
            .rows
            .is_empty(),
        "a known GUID may match no handlers"
    );
    let matched = snapshot.career.get(*first).ok_or("first faction group")?;
    assert!(
        !matched.rows.is_empty(),
        "the explicit handler faction matches"
    );
    for index in &matched.rows {
        let summary = snapshot.summaries.get(*index).ok_or("summary index")?;
        assert_eq!(
            snapshot
                .local_generator(summary)
                .and_then(|local| local.scope()?.value())
                .copied(),
            Some("Sector"),
            "indices resolve to the original summaries"
        );
    }
    assert!(
        matches!(notice.selection, Some(BoardSelection::Notice)),
        "notice board uses the shared notice group"
    );
    assert!(
        rest.iter().all(|row| row.selection.is_none()),
        "unrecognized boards remain unassigned"
    );
    Ok(())
}

fn check_local_links(payload: &Value) -> TestResult {
    let [local] = payload["localGenerators"]
        .as_array()
        .ok_or("local generators")?
        .as_slice()
    else {
        return Err("one shared local generator".into());
    };
    let rows = payload["summaries"].as_array().ok_or("summary rows")?;
    let mut links = rows
        .iter()
        .filter(|row| row["localGeneratorScope"] == "Sector")
        .peekable();
    let source = &local["source"];
    assert!(
        source["recordIndex"].is_number(),
        "physical generator index"
    );
    assert!(source["handlerIndex"].is_number(), "physical handler index");
    assert!(
        links.peek().is_some(),
        "the fixture references the local generator"
    );
    for row in links {
        assert_eq!(
            row["sourceRecordIndex"], source["recordIndex"],
            "generator join"
        );
        assert_eq!(row["handlerIndex"], source["handlerIndex"], "handler join");
    }
    Ok(())
}

#[test]
fn combined_board_candidates_keep_contracts_when_board_declarations_are_absent() -> TestResult {
    use p4kx_export::catalog_queries::{
        CatalogLanguageSelection, CatalogRecordSelection, with_board_candidates,
    };

    let dir = tempfile::tempdir()?;
    let path = crate::facts_fixture::write_archive(dir.path())?;
    let archive = p4kx_extraction::Archive::open_with_key(&path, Some(p4kx_testkit::test_key()))?;
    let response = with_board_candidates(
        &archive,
        CatalogRecordSelection::All,
        CatalogLanguageSelection::AllAvailable,
        None,
        |snapshot| serde_json::to_value(snapshot),
    )??;
    assert_eq!(response["coverage"]["boardAvailability"], "absent");
    assert_eq!(response["coverage"]["contractAvailability"], "available");
    assert_eq!(response["boards"], json!([]));
    assert!(
        response["summaries"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
    Ok(())
}

fn export(origin: DcbOrigin, filter: Option<&Filter>) -> TestResult<Value> {
    let (_folder, archive) = common::open(&fixture::database(), origin)?;
    let mut options = common::options();
    options.filter = filter;
    Ok(serde_json::from_slice(
        build_catalog(&archive, options.with_full_provenance())?.json(),
    )?)
}

fn check_candidate_values(
    parsed: &p4kx_export::catalog_queries::ParsedCatalogQueries<'_>,
    checked: &p4kx_export::catalog_queries::BoardCandidateSnapshot<'_, '_>,
) -> TestResult {
    use p4kx_export::catalog_queries::CatalogRecordSelection;
    use p4kx_extraction::EvidenceStatus;
    let all = CatalogRecordSelection::All;
    let view = parsed.values_only();
    let expected =
        view.with_contract_summaries(all, None, |summary| serde_json::to_value(summary.rows))??;
    view.with_board_candidates(all, None, |values| -> TestResult {
        assert!(
            matches!(values.evidence, EvidenceStatus::Unassessed),
            "candidate status"
        );
        assert!(
            matches!(values.summaries.evidence, EvidenceStatus::Unassessed),
            "summary status"
        );
        crate::sdk_marker_values::check(&checked.boards, &values.boards)?;
        assert_eq!(
            serde_json::to_value(values.summaries.rows)?,
            expected,
            "shared summaries"
        );
        assert_eq!(values.notice, checked.notice, "Notice links");
        assert_eq!(
            serde_json::to_value(values.career)?,
            serde_json::to_value(&checked.career)?,
            "Career groups"
        );
        assert_eq!(
            values.unassigned_career, checked.unassigned_career,
            "unassigned links"
        );
        Ok(())
    })?
}
