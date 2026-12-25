// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::tags::{TagPathSnapshot, with_tag_paths};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogPublicationMode, build_catalog_from};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceStatus};
use p4kx_testkit::DataForgeBuilder;
use serde_json::{Value, json};

use crate::catalog_tags_fixture::{self as fixture, at};
use crate::catalog_tags_states;
use crate::commodity_v3_fixture::{self as archive_fixture, DcbOrigin, TestResult};
use crate::commodity_v3_source_inventory::{body, reference_closure, uses};
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

const TABLE: &str = "/projections/tagPaths";

#[test]
fn tag_path_sdk_matches_the_encrypted_catalog_and_original_lineage() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = archive_fixture::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog: Value = serde_json::from_slice(
        build_catalog_from(&archive, &entry, options.with_full_provenance())?.json(),
    )?;
    with_tag_paths(&archive, CatalogRecordSelection::All, None, |snapshot| {
        verify_graph(&snapshot, &catalog)
    })??;
    verify_lineage(&catalog)
}

fn verify_graph(snapshot: &TagPathSnapshot<'_>, catalog: &Value) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let mut expected = at(catalog, TABLE)?.clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        json!({"availability": snapshot.availability, "rows": snapshot.rows}),
        expected,
        "the selective graph emits the same original winner rows as the Catalog"
    );
    assert!(
        snapshot.graph_inventory_complete(),
        "all candidate families were read despite cycle cuts and dangling edges"
    );
    assert_eq!(
        snapshot.graph_issues.duplicate(),
        1,
        "one GUID alias is cut"
    );
    assert!(
        snapshot.graph_issues.repeated() > 0,
        "a repeated edge or cycle is cut"
    );
    assert!(
        snapshot.graph_issues.dangling() > 0,
        "the dangling edge is visible"
    );
    Ok(())
}

fn verify_lineage(catalog: &Value) -> TestResult {
    reference_closure(catalog)?;
    let path = at(catalog, "/projections/tagPaths/rows/1/path")?;
    assert_eq!(
        path.get("containsEncryptedSource"),
        Some(&json!(true)),
        "the selected lineage was read from encrypted DataForge"
    );
    let lineage = uses(catalog, path)?;
    assert!(
        lineage.contains(&(4, body("tags[2]"), "selector".to_owned())),
        "the selected root comes from its actual TagDatabase occurrence"
    );
    assert!(
        lineage.contains(&(0, body("children[3]"), "selector".to_owned())),
        "the first actual child occurrence selects the lineage"
    );
    assert!(
        !lineage.contains(&(0, body("children[4]"), "selector".to_owned())),
        "the repeated occurrence did not select the lineage"
    );
    Ok(())
}

#[test]
fn tag_path_sdk_selects_the_first_guid_winner_or_one_physical_path() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let leaf = forge.record(1).ok_or("original leaf Record")?.guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::Guid(leaf),
        CatalogRecordSelection::RecordIndex(1),
    ] {
        parsed.with_tag_paths(selection, None, |snapshot| verify_leaf(&snapshot))??;
    }
    for index in [5, u32::MAX] {
        parsed.with_tag_paths(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                assert!(
                    snapshot.rows.is_empty(),
                    "aliases and missing indices have no path rows"
                );
                assert!(
                    snapshot.graph_inventory_complete(),
                    "the global survey proves the absence"
                );
                assert!(
                    matches!(snapshot.availability, DatasetAvailability::Available),
                    "the declared Tag family remains available"
                );
            },
        )?;
    }
    Ok(())
}

fn verify_leaf(snapshot: &TagPathSnapshot<'_>) -> TestResult {
    let [row] = snapshot.rows.as_slice() else {
        return Err("exactly the first physical Tag path".into());
    };
    let fields = row.fields()?;
    let parent = fields.parent_header().ok_or("selected parent header")?;
    assert_eq!(
        fields.record_index().value(),
        Some(&1),
        "first physical row wins"
    );
    assert_eq!(
        fields.path().value().map(String::as_str),
        Some("Root.Same"),
        "actual path"
    );
    assert_eq!(fields.depth().value(), Some(&1), "zero-based depth");
    assert_eq!(fields.listed().value(), Some(&true), "listed root lineage");
    assert_eq!(
        parent.record_index.value(),
        Some(&0),
        "the exact linked parent"
    );
    assert_eq!(
        fields.parent_origin().contains_encrypted_source(),
        Some(false),
        "the topology input was plain"
    );
    assert_eq!(
        serde_json::to_value(fields)?,
        serde_json::to_value(row)?,
        "the typed SDK and the producer use the same projection"
    );
    Ok(())
}

#[test]
fn tag_path_sdk_distinguishes_absent_and_unreadable_graphs() -> TestResult {
    let (_directory, archive) =
        archive_fixture::open(&DataForgeBuilder::new().version(8), DcbOrigin::Plain)?;
    with_tag_paths(&archive, CatalogRecordSelection::All, None, |snapshot| {
        assert!(snapshot.rows.is_empty(), "no Tag records were declared");
        assert!(
            snapshot.graph_inventory_complete(),
            "the empty survey is complete"
        );
        assert!(
            matches!(snapshot.availability, DatasetAvailability::Absent),
            "absent source family"
        );
    })?;
    let (_broken_directory, broken) = archive_fixture::open(
        &catalog_tags_states::unreadable_tag_definition(),
        DcbOrigin::Plain,
    )?;
    with_tag_paths(
        &broken,
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |snapshot| {
            assert!(
                snapshot.rows.is_empty(),
                "no row can stand in for a failed source"
            );
            assert!(
                !snapshot.graph_inventory_complete(),
                "the graph cannot prove absence"
            );
            assert_eq!(
                snapshot.graph_issues.unreadable(),
                1,
                "failure remains a graph outcome"
            );
            let [failed] = snapshot.graph_read_failures.as_slice() else {
                return Err("one exact unreadable original Record".into());
            };
            assert_eq!(
                failed.record().index(),
                0,
                "global coverage records this failed candidate"
            );
            Ok(())
        },
    )?
}

#[test]
fn tag_path_sdk_cancellation_stops_before_publishing_a_snapshot() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Plain)?;
    let token = CancelToken::new();
    token.cancel();
    let result: Result<(), _> =
        with_tag_paths(&archive, CatalogRecordSelection::All, Some(&token), |_| {
            panic!("a cancelled graph cannot publish a snapshot");
        });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "typed cancellation"
    );
    Ok(())
}

#[test]
fn tag_path_values_keep_winners_topology_and_unassessed_parent_headers() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let leaf = entry.open()?.record(1).ok_or("Tag leaf")?.guid();
    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::Guid(leaf),
        CatalogRecordSelection::RecordIndex(1),
        CatalogRecordSelection::RecordIndex(5),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        parsed
            .values_only()
            .with_tag_paths(selection, None, |values| -> TestResult {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "explicit opt-in"
                );
                parsed.with_tag_paths(selection, None, |checked| {
                    assert_eq!(values.build, checked.build, "Archive build");
                    assert_eq!(
                        json!(values.availability),
                        json!(checked.availability),
                        "family"
                    );
                    assert_eq!(values.graph_issues, checked.graph_issues, "graph outcomes");
                    assert_eq!(
                        values.graph_read_failures, checked.graph_read_failures,
                        "graph reads"
                    );
                    sdk_marker_values::check(&checked.rows, &values.rows)
                })?
            })??;
    }
    Ok(())
}

#[test]
fn tag_path_values_retain_graph_failures_outside_the_selected_rows() -> TestResult {
    let (_directory, archive) = archive_fixture::open(
        &catalog_tags_states::unreadable_tag_definition(),
        DcbOrigin::Plain,
    )?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    parsed.values_only().with_tag_paths(
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |values| -> TestResult {
            assert!(values.rows.is_empty(), "missing physical row");
            assert_eq!(values.graph_issues.unreadable(), 1, "failed graph read");
            let [failed] = values.graph_read_failures.as_slice() else {
                return Err("one original graph failure".into());
            };
            assert_eq!(failed.record().index(), 0, "physical index");
            Ok(())
        },
    )?
}
