// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::CatalogQuerySession;
use p4kx_export::catalog_queries::equipment::AlignmentDependencyState;
use p4kx_extraction::SourceValueState;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestValue};

use super::{TestResult, common, fixture};
use crate::commodity_v3_fixture::DcbOrigin;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

fn ship() -> TestEntity {
    TestEntity::new(
        fixture::SHIP,
        "FixtureUnreadableHost",
        "libs/foundry/records/entities/spaceships/fixture_unreadable_host.xml",
    )
    .vehicle("", "")
}

#[test]
fn broken_component_preserves_the_failure_and_the_readable_sibling() -> TestResult {
    const CRAFTER: &str = "CrafterComponentParams";
    let broken = [u32::MAX.to_le_bytes(), 0_u32.to_le_bytes()].concat();
    let host = ship()
        .component(TestValue::Raw(broken))
        .component(TestValue::Struct(TestInstance::new(CRAFTER)));
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(TestStruct::new(CRAFTER).parent("DataForgeComponentParams"))
        .record(host.record());
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let checked = parsed.read_ship_facility_placements(0, None)?;
    let values = parsed
        .values_only()
        .read_ship_facility_placements(0, None)?;
    assert_eq!(values.rows().len(), 1, "readable sibling retained");
    sdk_marker_values::check(&checked.rows, values.rows())?;
    let [failed] = values.configuration_read_failures.as_slice() else {
        return Err("one owner with unreadable components".into());
    };
    assert_eq!(failed.record_index, 0, "physical owner");
    assert_eq!(
        failed.state,
        AlignmentDependencyState::IncompleteProjection,
        "failed component slot"
    );
    assert_eq!(
        values.configuration_read_failures, checked.configuration_dependencies,
        "configuration failures"
    );
    assert_eq!(
        values.coverage.room_read_failures, checked.coverage.dependencies,
        "room failures"
    );
    Ok(())
}

fn assert_serialized_resolution_error(wire: &serde_json::Value) {
    assert_eq!(
        wire.pointer("/coverage/resolutionError")
            .and_then(serde_json::Value::as_str),
        Some("unreadable_record"),
        "serialized failure"
    );
}

#[test]
fn unreadable_ship_reports_resolution_and_room_failures() -> TestResult {
    let ship = ship().record().with_instance_index(u16::MAX);
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8)).record(ship);
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let checked = parsed.read_ship_facility_placements(0, None)?;
    let values = parsed.values_only();
    let direct = values.read_ship_facility_placements(0, None)?;
    assert_eq!(
        direct.coverage.root_state,
        SourceValueState::Present,
        "admitted Ship"
    );
    assert_eq!(
        direct.coverage.loadout_state,
        SourceValueState::Unreadable,
        "failed Loadout"
    );
    let error = direct
        .coverage
        .resolution_error
        .as_ref()
        .ok_or("resolution failure")?;
    assert_eq!(error.kind(), "unreadable_record", "original resolver error");
    assert_eq!(
        direct.coverage.room_read_failures, checked.coverage.dependencies,
        "failed room reads"
    );
    let [failed] = direct.coverage.room_read_failures.as_slice() else {
        return Err("one reached room owner".into());
    };
    assert_eq!(failed.record_index, 0, "physical owner");
    assert_eq!(
        failed.vehicle_rooms,
        Some(AlignmentDependencyState::UnreadableBody),
        "vehicle declarations"
    );
    assert_eq!(
        failed.item_rooms,
        Some(AlignmentDependencyState::UnreadableBody),
        "item declarations"
    );
    assert!(
        direct.configuration_read_failures.is_empty(),
        "failed resolution reaches no configurations"
    );
    let wire = serde_json::to_value(&direct)?;
    assert_serialized_resolution_error(&wire);
    let summary = values.visit_ship_facility_placements(None, |owner| -> TestResult {
        assert_eq!(serde_json::to_value(owner)?, wire, "visited failure");
        Ok(())
    })?;
    assert_eq!(summary.failed_roots, [0], "failed physical root");
    assert_eq!(summary.owner_count, 1, "failed owner is delivered");
    assert_eq!(summary.placement_count, 0, "no invented placement");
    Ok(())
}
