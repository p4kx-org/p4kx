// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    MissionLocationTemplateSnapshot,
};
use p4kx_export::{CatalogPublicationMode, build_catalog};
use p4kx_extraction::SourceValueState;
use p4kx_testkit::DataForgeBuilder;
use serde_json::Value;

use crate::catalog_contracts::location_vocabulary::fixture as classification_fixture;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as original;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[path = "mission_location_sdk_arena.rs"]
mod arena;
#[path = "mission_location_sdk_configuration.rs"]
mod configuration;
#[path = "mission_location_sdk_examples.rs"]
mod examples;
#[path = "mission_location_sdk_fixture.rs"]
mod fixture;
#[path = "mission_location_sdk_input.rs"]
mod input;
#[path = "mission_location_sdk_proof.rs"]
mod proof;
#[path = "mission_location_sdk_rows.rs"]
mod rows;
#[path = "mission_location_sdk_spawn.rs"]
mod spawn;
#[path = "mission_location_sdk_spawn_examples.rs"]
mod spawn_examples;

#[test]
fn configuration_limits_and_security_reference_have_complete_typed_access() -> TestResult {
    verify_fixture(&super::database(), |snapshot, _| examples::limits(snapshot))
}

#[test]
fn spawn_limits_and_tag_slots_have_complete_typed_access() -> TestResult {
    verify_fixture(&super::auto_spawn::database(), spawn_examples::spawn)
}

#[test]
fn repeated_inventory_has_typed_values_and_separate_original_occurrences() -> TestResult {
    verify_fixture(
        &super::auto_spawn::inventory_database(),
        spawn_examples::inventory,
    )
}

#[test]
fn module_inputs_properties_and_authored_payloads_have_complete_typed_access() -> TestResult {
    verify_fixture(&super::mission_module::database(), |snapshot, _| {
        examples::module(snapshot)
    })
}

#[test]
fn classification_reference_headers_keep_resolved_null_and_dangling_states() -> TestResult {
    verify_fixture(
        &classification_fixture::template_database("MissionLocationData"),
        |snapshot, _| examples::classification(snapshot),
    )
}

#[test]
fn tag_names_and_dangling_guid_cells_have_complete_typed_access() -> TestResult {
    verify_fixture(&crate::spawns_fixture::database(), examples::tags)
}

#[test]
fn entity_cluster_member_guid_preserves_an_original_nonnull_reference() -> TestResult {
    verify_fixture(&fixture::entity_cluster(), |snapshot, _| {
        examples::entity_cluster(snapshot)
    })
}

fn verify_fixture(
    database: &DataForgeBuilder,
    verify: impl Fn(&MissionLocationTemplateSnapshot<'_>, &[Value]) -> TestResult,
) -> TestResult {
    for (origin, marker) in [
        (DcbOrigin::Plain, Some(false)),
        (DcbOrigin::Encrypted, Some(true)),
        (DcbOrigin::Unknown, None),
    ] {
        let (_directory, archive) = common::open(database, origin)?;
        let mut options = common::options();
        options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
        let full = build_catalog(&archive, options.with_full_provenance())?;
        let catalog: Value = serde_json::from_slice(full.json())?;
        let full_rows = original::at(&catalog, "/missionLocationTemplates")?;
        proof::verify_full_origins(full_rows, full.summary().source_inventory())?;
        original::closure(&catalog)?;
        let mut expected = full_rows.clone();
        project_full_value(&mut expected)?;
        let full_rows = full_rows.as_array().ok_or("physical location rows")?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selection = CatalogRecordSelection::All;
        parsed.with_mission_location_templates(selection, None, |snapshot| {
            verify_snapshot(&snapshot, &expected, marker)?;
            crate::mission_location_values::check(&parsed, selection, &snapshot)?;
            verify(&snapshot, full_rows)
        })??;
    }
    Ok(())
}

fn verify_snapshot(
    snapshot: &MissionLocationTemplateSnapshot<'_>,
    expected: &Value,
    marker: Option<bool>,
) -> TestResult {
    assert!(
        matches!(snapshot.availability, DatasetAvailability::Available),
        "declared family"
    );
    assert!(
        snapshot.build.is_none(),
        "the fixture has no installed Build"
    );
    assert!(
        snapshot.requested_languages.is_empty(),
        "explicit empty locale selection"
    );
    assert!(
        snapshot.available_languages.is_empty(),
        "no locale payloads needed"
    );
    assert!(!snapshot.rows.is_empty(), "at least one original template");
    assert!(
        snapshot.coverage.unreadable_headers.is_empty(),
        "synthetic headers remain readable"
    );
    assert!(
        snapshot.coverage.unreadable_bodies.is_empty(),
        "synthetic bodies remain readable"
    );
    assert!(
        snapshot.localization_notes.is_empty(),
        "no localization decoding was requested"
    );
    assert_marker_inventory(&snapshot.source_inventory);
    assert_eq!(
        &serde_json::to_value(&snapshot.rows)?,
        expected,
        "canonical marker rows"
    );
    let mut view = proof::View::default();
    for row in &snapshot.rows {
        assert_eq!(
            view.row(row)?,
            serde_json::to_value(row)?,
            "every serialized nested field is reachable through the typed API"
        );
        if row.configuration().state() == SourceValueState::Present {
            assert_eq!(
                row.configuration().origin().contains_encrypted_source(),
                marker,
                "the caller sees the actual original DCB origin"
            );
        }
        let _position = row.record_index();
    }
    assert!(
        view.cells > 0,
        "typed cells were checked against canonical marker rows"
    );
    Ok(())
}
