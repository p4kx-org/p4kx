// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    AlignmentDependencyState, FacilityPlacementScope, FacilityPlacementValues,
};
use p4kx_export::catalog_queries::{CatalogQuerySession, ParsedCatalogQueries};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus, SourceValueState};
use serde_json::Value;

use super::fixture::{self, Case};
use super::{TestResult, common};
use crate::catalog_facility_instance_fixture as loadouts;
use crate::commodity_v3_fixture::DcbOrigin;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

#[test]
fn values_preserve_physical_positions_transforms_attributes_and_findings() -> TestResult {
    for case in [
        Case::Direct,
        Case::Devices,
        Case::Gateway,
        Case::RepeatedStream,
        Case::NestedChildren,
        Case::ChildFaults,
        Case::ItemRooms,
        Case::ShipFrame,
        Case::HelperFrame,
        Case::HelperAtOrigin,
        Case::HelperRepeatsRotation,
        Case::MissingHelper,
        Case::AmbiguousHelper,
        Case::AmbiguousModel,
        Case::InvalidOffset,
        Case::MissingOffset,
        Case::MissingStreamAndChild,
        Case::AmbiguousStream,
        Case::AmbiguousClass,
        Case::UnreadableClass,
        Case::LossyDescriptor,
        Case::UnexpectedDescriptorRoot,
        Case::LossyChunk,
    ] {
        let (_folder, archive) = fixture::archive(case)?;
        let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
        let parsed = session.parsed(None)?;
        check_ship_values(&parsed, case)?;
    }
    Ok(())
}

fn check_ship_values(parsed: &ParsedCatalogQueries<'_>, case: Case) -> TestResult {
    let checked = parsed.read_ship_facility_placements(0, None)?;
    let values = parsed
        .values_only()
        .read_ship_facility_placements(0, None)?;
    assert_eq!(
        values.coverage.scope,
        FacilityPlacementScope::Ship,
        "combined query"
    );
    assert_eq!(
        values.coverage.root_state, checked.coverage.root_state,
        "physical root"
    );
    assert_eq!(
        values.coverage.loadout_state, checked.coverage.loadout_state,
        "Loadout state"
    );
    sdk_marker_values::check(&checked.rows, values.rows())?;
    sdk_marker_values::check(&checked.coverage.rows, values.coverage.rows())?;
    let rooms = parsed
        .values_only()
        .read_facility_interior_coverage(0, None)?;
    assert_eq!(
        rooms.scope,
        FacilityPlacementScope::Coverage,
        "room traversal"
    );
    assert!(
        matches!(rooms.evidence, EvidenceStatus::Unassessed),
        "coverage evidence"
    );
    sdk_marker_values::check(&checked.coverage.rows, rooms.rows())?;
    if matches!(case, Case::UnreadableClass) {
        let [failure] = rooms.room_read_failures.as_slice() else {
            return Err("one unreadable interior class".into());
        };
        assert_eq!(failure.record_index, 2, "physical class");
        assert_eq!(
            failure.facility_class,
            Some(AlignmentDependencyState::UnreadableBody),
            "configuration read"
        );
        assert_eq!(
            values.coverage.room_read_failures, rooms.room_read_failures,
            "same failed class"
        );
        assert!(
            values.configuration_read_failures.is_empty(),
            "mounted class remained readable"
        );
    }
    assert!(
        rooms.rows().iter().all(|row| !row.is_complete()),
        "no room proves complete coverage"
    );
    Ok(())
}

#[test]
fn loadout_values_preserve_docking_xml_nested_positions_and_unresolved_targets() -> TestResult {
    for ((_folder, archive), dangling) in [
        (
            common::open(&loadouts::database(), DcbOrigin::Encrypted)?,
            true,
        ),
        (loadouts::encrypted_xml_archive()?, false),
    ] {
        let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
        let parsed = session.parsed(None)?;
        for index in [0, 3, 4, u32::MAX] {
            let checked = parsed.read_loadout_facility_placements(index, None)?;
            let values = parsed
                .values_only()
                .read_loadout_facility_placements(index, None)?;
            assert_eq!(
                values.coverage.loadout_state, checked.loadout_state,
                "Loadout presence"
            );
            assert_eq!(
                values.coverage.ship_record_index, index,
                "physical selector"
            );
            assert!(values.coverage.rows().is_empty(), "Loadout skips rooms");
            sdk_marker_values::check(&checked.rows, values.rows())?;
        }
        let summary = parsed.values_only().visit_loadout_facility_placements(
            None,
            |owner| -> TestResult {
                let index = owner.coverage.ship_record_index;
                let checked = parsed.read_loadout_facility_placements(index, None)?;
                sdk_marker_values::check(&checked.rows, owner.rows())?;
                if index == 0 && dangling {
                    assert!(
                        owner
                            .coverage
                            .loadout_issues
                            .contains(&"dangling_reference"),
                        "resolver issues survive projection"
                    );
                }
                Ok(())
            },
        )?;
        assert_eq!(
            summary.owner_count, 2,
            "docked Ship remains a separate owner"
        );
        assert_eq!(summary.coverage_count, 0, "no room traversal");
    }
    Ok(())
}

#[test]
fn visits_keep_empty_owners_order_and_unassessed_summaries() -> TestResult {
    for (case, expected_roots, interior, combined, rooms) in [
        (Case::VisitorRoots, &[3, 4, 5, 0][..], 8, 8, 5),
        (Case::Devices, &[0], 4, 5, 2),
    ] {
        let (_folder, archive) = fixture::archive(case)?;
        let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
        let parsed = session.parsed(None)?;
        check_visit(
            &parsed,
            FacilityPlacementScope::Interior,
            expected_roots,
            interior,
            rooms,
        )?;
        check_visit(
            &parsed,
            FacilityPlacementScope::Ship,
            expected_roots,
            combined,
            rooms,
        )?;
        check_sparse(&parsed)?;
    }
    Ok(())
}

fn check_visit(
    parsed: &ParsedCatalogQueries<'_>,
    scope: FacilityPlacementScope,
    expected_roots: &[u32],
    placements: usize,
    rooms: usize,
) -> TestResult {
    let mut visited_roots = Vec::new();
    let visit = |owner: &FacilityPlacementValues| {
        visited_roots.push(owner.coverage.ship_record_index);
        check_visited_owner(parsed, scope, owner)
    };
    let summary = if scope == FacilityPlacementScope::Ship {
        parsed
            .values_only()
            .visit_ship_facility_placements(None, visit)?
    } else {
        parsed
            .values_only()
            .visit_facility_interior_placements(None, visit)?
    };
    assert_eq!(
        visited_roots, expected_roots,
        "physical roots in canonical order"
    );
    assert_eq!(
        summary.owner_count,
        visited_roots.len(),
        "all admitted roots"
    );
    assert_eq!(summary.placement_count, placements, "all occurrences");
    assert_eq!(summary.coverage_count, rooms, "including missing rooms");
    let wire = serde_json::to_value(summary)?;
    assert_unassessed(&wire, "terminal evidence");
    assert!(
        wire.get("incompleteOwnerCount").is_none(),
        "no inferred completeness"
    );
    Ok(())
}

fn check_visited_owner(
    parsed: &ParsedCatalogQueries<'_>,
    scope: FacilityPlacementScope,
    owner: &FacilityPlacementValues,
) -> TestResult {
    let index = owner.coverage.ship_record_index;
    assert_eq!(owner.coverage.scope, scope, "requested scope");
    assert!(
        matches!(owner.evidence, EvidenceStatus::Unassessed),
        "owner evidence"
    );
    assert!(
        matches!(owner.coverage.evidence, EvidenceStatus::Unassessed),
        "room evidence"
    );
    let values = parsed.values_only();
    let (rows, coverage, direct) = if scope == FacilityPlacementScope::Ship {
        let checked = parsed.read_ship_facility_placements(index, None)?;
        (
            checked.rows,
            checked.coverage,
            values.read_ship_facility_placements(index, None)?,
        )
    } else {
        let checked = parsed.read_facility_interior_placements(index, None)?;
        (
            checked.rows,
            checked.coverage,
            values.read_facility_interior_placements(index, None)?,
        )
    };
    sdk_marker_values::check(&rows, owner.rows())?;
    sdk_marker_values::check(&coverage.rows, owner.coverage.rows())?;
    assert_eq!(
        serde_json::to_value(owner)?,
        serde_json::to_value(direct)?,
        "selected and visited values"
    );
    if index == 4 {
        assert!(
            owner.rows().is_empty() && owner.coverage.rows().is_empty(),
            "empty Ship"
        );
    }
    Ok(())
}

fn assert_unassessed(wire: &Value, context: &str) {
    assert_eq!(
        wire.get("evidence").and_then(Value::as_str),
        Some("unassessed"),
        "{context}"
    );
}

fn check_sparse(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let sparse = parsed
        .values_only()
        .read_facility_interior_placements(u32::MAX, None)?;
    assert_eq!(
        sparse.coverage.root_state,
        SourceValueState::Absent,
        "unknown physical root"
    );
    assert!(sparse.rows().is_empty(), "no fallback to another owner");
    let wire = serde_json::to_value(sparse)?;
    assert_unassessed(&wire, "empty owner");
    let coverage = wire.get("coverage").ok_or("missing room coverage")?;
    assert_unassessed(coverage, "empty traversal");
    assert!(
        wire.get("version").is_none() && wire.get("complete").is_none(),
        "no checked receipt"
    );
    assert!(coverage.get("complete").is_none(), "no room completeness");
    let checked = parsed.read_ship_facility_placements(0, None)?;
    let first = checked.rows.first().ok_or("checked occurrence")?;
    assert_eq!(
        first.ship_record_index().origin().evidence_mode(),
        EvidenceMode::Checked,
        "next read stays checked"
    );
    Ok(())
}

#[path = "catalog_facility_value_failures.rs"]
mod failures;

#[test]
fn visits_return_the_first_callback_error_and_honor_cancellation() -> TestResult {
    let (_folder, archive) = fixture::archive(Case::VisitorRoots)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let mut calls = 0;
    let stopped = values.visit_ship_facility_placements(None, |_| -> TestResult {
        calls += 1;
        Err("stop at ship".into())
    });
    let error = stopped.err().ok_or("expected visitor failure")?;
    assert_eq!(error.to_string(), "stop at ship", "first error");
    assert_eq!(calls, 1, "no subsequent owner");
    let cancel = CancelToken::new();
    let result = values.visit_facility_interior_placements::<CatalogError>(Some(&cancel), |_| {
        calls += 1;
        cancel.cancel();
        Ok(())
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    assert_eq!(calls, 2, "no later callback");
    assert!(
        matches!(
            values.read_loadout_facility_placements(0, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled selection"
    );
    Ok(())
}
