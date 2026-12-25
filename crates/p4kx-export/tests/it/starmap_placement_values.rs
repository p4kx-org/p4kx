// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::ArchiveValuesOnly;
use p4kx_export::catalog_queries::starmap::{
    self, ContainerPlacementEvent, ContainerPlacementSelection, ContainerPlacementValueEvent,
    ContainerRootStatus, LocationPhysicsDescriptorSelection,
};
use p4kx_export::{
    CatalogError, EntryOperation, ExportDiagnosticCode, ExportDiagnosticStage,
    StarmapTraversalBudget,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};
use serde_json::Value;

use super::super::{self as containers, ROOT, TILE, location_instances, location_physics};
use super::visit_fixture;
use crate::health_origin_fixture::TestResult;
use crate::sdk_marker_values as markers;

#[test]
fn values_preserve_root_order_and_unreadable_or_missing_targets() -> TestResult {
    for broken in [false, true] {
        let input = visit_fixture::source_fixture(broken)?;
        let archive = &input.archive;
        let view = ArchiveValuesOnly::new(archive);
        let checked = starmap::read_container_system_roots(archive, None)?;
        let roots = view.read_container_system_roots(None)?;
        assert!(
            matches!(roots.evidence, EvidenceStatus::Unassessed),
            "directory survey"
        );
        assert_eq!(roots.roots.len(), checked.roots.len(), "physical groups");
        for (root, observed) in checked.roots.iter().zip(&roots.roots) {
            markers::check(
                &[(&root.system, &root.status, &root.candidates)],
                &[(&observed.system, &observed.status, &observed.candidates)],
            )?;
        }
        let root = containers::entry_index(archive, ROOT)?;
        let selected = ContainerPlacementSelection::SystemRoot(root);
        for budget in [
            StarmapTraversalBudget::new(),
            StarmapTraversalBudget::new().with_placed_children_per_system(1),
            StarmapTraversalBudget::new().with_source_children(0),
        ] {
            let checked = starmap::read_container_placements(archive, selected, budget, None)?;
            let values = view.read_container_placements(selected, budget, None)?;
            markers::check(&checked.container_instances, &values.container_instances)?;
            markers::check(
                &checked.unresolved_container_links,
                &values.unresolved_container_links,
            )?;
            let observed = values.observations;
            let expected = checked.coverage;
            assert_eq!(observed.root, expected.root, "physical root");
            assert_eq!(
                observed.missing_containers, expected.missing_containers,
                "missing"
            );
            assert_eq!(
                observed.unreadable_containers, expected.unreadable_containers,
                "read errors"
            );
            assert_eq!(
                observed.malformed_children, expected.malformed_children,
                "malformed"
            );
            assert_eq!(
                observed.placement_budget_exhausted, expected.placement_budget_exhausted,
                "budget"
            );
        }
    }
    Ok(())
}

#[test]
fn values_keep_physical_failures_before_the_route_budget_stops_the_walk() -> TestResult {
    let input = visit_fixture::source_fixture(true)?;
    let archive = &input.archive;
    let view = ArchiveValuesOnly::new(archive);
    let root = containers::entry_index(archive, ROOT)?;
    let tile = usize::try_from(containers::entry_index(archive, TILE)?)?;
    let selection = ContainerPlacementSelection::SystemRoot(root);
    let budget = StarmapTraversalBudget::new().with_placed_children_per_system(0);
    let selected = view.read_container_placements(selection, budget, None)?;
    assert!(
        selected.unresolved_container_links.is_empty(),
        "no Child reached"
    );
    let [row] = selected.container_instances.as_slice() else {
        return Err("only the root occurrence is in budget".into());
    };
    let event = ContainerPlacementEvent::Instance(row);
    assert!(
        matches!(event, ContainerPlacementEvent::Instance(_)),
        "checked event"
    );
    let locations = view.read_location_instances(selection, budget, None)?;
    for observed in [selected.observations, locations.observations] {
        assert_eq!(observed.attempted_descriptors, 2, "physical reads");
        assert_eq!(observed.unreadable_containers, 0, "visited occurrences");
        assert!(observed.placement_budget_exhausted, "stopped walk");
        let [failed] = observed.failed_entries.as_slice() else {
            return Err("one failed descriptor despite two declared routes".into());
        };
        assert_eq!(failed.entry_index, Some(tile), "broken Tile");
        assert_eq!(
            failed.container_entry_index, None,
            "opening outer container"
        );
        assert_eq!(failed.operation, EntryOperation::ContainerDirectory);
        assert_eq!(failed.stage, ExportDiagnosticStage::SourceRead);
        assert_eq!(failed.code, ExportDiagnosticCode::SourceReadFailure);
    }
    Ok(())
}

#[test]
fn values_visits_distinguish_one_broken_tile_from_two_unreadable_routes() -> TestResult {
    let input = visit_fixture::source_fixture(true)?;
    let view = ArchiveValuesOnly::new(&input.archive);
    let locations = view.visit_location_placements(None, |_| Ok(()))?;
    let [first, second] = locations.roots.as_slice() else {
        return Err("two physical roots".into());
    };
    assert_eq!(first.failed_entries.len(), 1, "one physical failure");
    assert_eq!(first.unreadable_containers, 2, "two unreadable occurrences");
    assert!(second.failed_entries.is_empty(), "separate root survey");
    let mut expected = locations.roots.iter();
    let visit = view.visit_container_placements(None, |event| {
        if let ContainerPlacementValueEvent::RootCompleted(root) = event {
            let observed = expected.next().ok_or(CatalogError::Cancelled)?;
            assert_eq!(root.observations.failed_entries, observed.failed_entries);
        }
        Ok(())
    })?;
    assert_eq!(visit.visited_roots, 2, "both completed");
    assert!(expected.next().is_none(), "all root outcomes checked");
    Ok(())
}

#[test]
fn values_preserve_nested_locations_and_exact_external_routes() -> TestResult {
    let input = location_instances::source()?;
    let archive = &input.archive;
    let root = containers::entry_index(archive, ROOT)?;
    let view = ArchiveValuesOnly::new(archive);
    let selection = ContainerPlacementSelection::SystemRoot(root);
    let budget = StarmapTraversalBudget::new();
    let checked = starmap::read_location_instances(archive, selection, budget, None)?;
    let values = view.read_location_instances(selection, budget, None)?;
    markers::check(&checked.location_instances, &values.location_instances)?;
    for row in &checked.location_instances {
        let key = row.instance_id().value().ok_or("physical occurrence")?;
        let exact = ContainerPlacementSelection::ExactOccurrence {
            root_entry_index: root,
            child_node_indices: key.child_node_indices(),
            external_child_step_indices: key.external_child_step_indices(),
        };
        let observed = view.read_location_instances(exact, budget, None)?;
        markers::check(std::slice::from_ref(row), &observed.location_instances)?;
    }
    let mut visited = Vec::new();
    let summary = view.visit_location_placements(None, |row| {
        visited.push(serde_json::to_value(row).map_err(CatalogError::Json)?);
        Ok(())
    })?;
    markers::check(&checked.location_instances, &visited)?;
    assert_eq!(summary.instances, visited.len(), "stream count");
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "visit"
    );
    let empty = view.read_location_instances(
        ContainerPlacementSelection::SystemRoot(containers::entry_index(archive, TILE)?),
        budget,
        None,
    )?;
    assert_eq!(
        empty.observations.root,
        ContainerRootStatus::Absent,
        "physical non-root"
    );
    assert!(empty.location_instances.is_empty(), "non-root");
    assert!(
        matches!(empty.evidence, EvidenceStatus::Unassessed),
        "empty result"
    );
    Ok(())
}

#[test]
fn values_keep_grid_identity_and_descriptor_selector_failures() -> TestResult {
    let input = location_physics::with_grid(location_physics::GRID)?;
    let archive = &input.archive;
    let view = ArchiveValuesOnly::new(archive);
    let container = containers::entry_index(archive, TILE)?;
    for selection in [
        LocationPhysicsDescriptorSelection::new(container, 0),
        LocationPhysicsDescriptorSelection::new(container, 1),
        LocationPhysicsDescriptorSelection::new(u32::MAX, 0),
    ] {
        let checked = starmap::read_location_physics_descriptor(archive, selection, None)?;
        let observed = view.read_location_physics_descriptor(selection, None)?;
        assert_eq!(observed.status, checked.status, "physical descriptor");
        markers::check(
            &[(
                &checked.present,
                &checked.descriptor,
                checked.grid.as_deref(),
            )],
            &[(
                &observed.present,
                &observed.descriptor,
                observed.grid.as_deref(),
            )],
        )?;
    }
    let root = containers::entry_index(archive, ROOT)?;
    let checked = containers::read_root(archive, root)?;
    let values = view.read_container_placements(
        ContainerPlacementSelection::SystemRoot(root),
        StarmapTraversalBudget::new(),
        None,
    )?;
    let visit = view.visit_location_placements(None, |_| Ok(()))?;
    let [grid] = checked.location_physics_grids.as_slice() else {
        return Err("one expected grid".into());
    };
    for grids in [values.location_physics_grids, visit.location_physics_grids] {
        let [observed] = grids.as_slice() else {
            return Err("one grid for repeated occurrences".into());
        };
        markers::check(&[grid.as_ref()], &[observed.as_ref()])?;
    }
    Ok(())
}

#[test]
fn values_visit_emits_ordered_rows_and_keeps_nested_reads_checked() -> TestResult {
    let input = visit_fixture::source_fixture(true)?;
    let archive = &input.archive;
    let mut checked: Vec<Value> = Vec::new();
    let control = starmap::visit_container_placements(archive, None, |event| {
        checked.push(match event {
            ContainerPlacementEvent::Instance(row) => {
                serde_json::to_value(row).map_err(CatalogError::Json)?
            }
            ContainerPlacementEvent::UnresolvedLink(row) => {
                serde_json::to_value(row).map_err(CatalogError::Json)?
            }
            ContainerPlacementEvent::RootCompleted(root) => root.root_entry_index.into(),
            _ => return Err(CatalogError::Cancelled),
        });
        Ok(())
    })?;
    let mut values: Vec<Value> = Vec::new();
    let summary = ArchiveValuesOnly::new(archive).visit_container_placements(None, |event| {
        values.push(match event {
            ContainerPlacementValueEvent::Instance(row) => {
                serde_json::to_value(row).map_err(CatalogError::Json)?
            }
            ContainerPlacementValueEvent::UnresolvedLink(row) => {
                serde_json::to_value(row).map_err(CatalogError::Json)?
            }
            ContainerPlacementValueEvent::RootCompleted(root) => {
                let roots = starmap::read_container_system_roots(archive, None)?;
                assert_eq!(
                    roots.directory_origin.evidence_mode(),
                    EvidenceMode::Checked,
                    "nested survey"
                );
                assert!(
                    matches!(root.observations.evidence, EvidenceStatus::Unassessed),
                    "completion"
                );
                root.observations.root_entry_index.into()
            }
            _ => return Err(CatalogError::Cancelled),
        });
        Ok(())
    })?;
    markers::check(&checked, &values)?;
    assert_eq!(summary.rows, control.rows, "stream counts");
    assert_eq!(
        summary.visited_roots, control.visited_roots,
        "visited roots"
    );
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "stream"
    );
    Ok(())
}

#[test]
fn values_visits_stop_at_the_first_error_or_cancellation() -> TestResult {
    let input = location_instances::source()?;
    let view = ArchiveValuesOnly::new(&input.archive);
    let mut seen = 0;
    let interrupted = view.visit_location_placements(None, |_| {
        seen += 1;
        Err(CatalogError::Cancelled)
    });
    assert!(
        matches!(interrupted, Err(CatalogError::Cancelled)),
        "callback error"
    );
    assert_eq!(seen, 1, "no later callbacks");
    let cancel = CancelToken::new();
    let mut count = 0;
    let interrupted = view.visit_container_placements(Some(&cancel), |_| {
        count += 1;
        cancel.cancel();
        Ok(())
    });
    assert!(
        matches!(interrupted, Err(CatalogError::Cancelled)),
        "cancelled visit"
    );
    assert_eq!(count, 1, "no terminal event after cancellation");
    assert!(
        matches!(
            view.read_container_system_roots(Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled survey"
    );
    Ok(())
}
