// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::LoadoutError;
use p4kx_export::catalog_queries::equipment::resource_topology::{
    ResourceTopologyDependencyRole, ResourceTopologyPlacementSnapshot, ResourceTopologyRootState,
    read_resource_topology_placements,
};
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{Archive, CancelToken, EvidenceStatus};
use p4kx_testkit::TestEntity;
use serde_json::Value;

use super::{catalog_from, fixture, proof};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

#[test]
fn topology_values_preserve_docking_and_contextual_endpoints() -> TestResult {
    for source in [
        fixture::GraphSource::Database,
        fixture::GraphSource::Vehicle,
    ] {
        let (_folder, archive) = fixture::graph_archive_for(source)?;
        let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
        let parsed = session.parsed(None)?;
        for record in [0, 3] {
            let values = parsed
                .values_only()
                .read_resource_topology_placements(record, None)?;
            let checked = parsed.read_resource_topology_placements(record, None)?;
            assert_eq!(values.build, checked.build, "Archive identity");
            assert_eq!(values.root_state, checked.root_state, "root selection");
            assert_eq!(values.ship_record_index, record, "physical index");
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "topology"
            );
            assert!(values.resolution_error.is_none(), "resolved root");
            sdk_marker_values::check(checked.loadout.as_slice(), values.loadout.as_slice())?;
            let checked = checked.placements;
            let projected = values.placements;
            let mut rows = serde_json::to_value(&projected)?;
            let nodes = rows
                .pointer_mut("/resourceNetworkNodes/rows")
                .and_then(Value::as_array_mut)
                .ok_or("node array")?;
            for node in nodes {
                let evidence = node.as_object_mut().ok_or("node")?.remove("evidence");
                assert_eq!(
                    evidence.as_ref().and_then(Value::as_str),
                    Some("unassessed"),
                    "node status"
                );
            }
            if record == 0 {
                assert!(
                    projected
                        .resource_network_nodes()
                        .rows
                        .iter()
                        .any(|node| node
                            .vehicle_boundary()
                            .and_then(p4kx_extraction::SourcedValue::value)
                            == Some(&true)),
                    "docked Ship remains a boundary"
                );
            }
            if checked.resource_network_nodes().rows.is_empty()
                && checked.resource_network_link_bindings().rows.is_empty()
                && checked.room_association_bindings().rows.is_empty()
            {
                assert_eq!(serde_json::to_value(&checked)?, rows, "empty topology");
            } else {
                sdk_marker_values::check(&[checked], &[rows])?;
            }
        }
    }
    Ok(())
}

#[test]
fn topology_values_keep_exact_selection_even_without_a_row() -> TestResult {
    let (_folder, archive) =
        common::open(&fixture::physical_identity_database(), DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    for (index, expected) in [
        (0, ResourceTopologyRootState::NotAdmitted),
        (u32::MAX, ResourceTopologyRootState::MissingRecord),
    ] {
        let result = values.read_resource_topology_placements(index, None)?;
        assert_eq!(result.root_state, expected, "unselected root");
        assert!(result.loadout.is_none(), "no fabricated Loadout");
        assert!(
            matches!(result.evidence, EvidenceStatus::Unassessed),
            "empty result"
        );
    }
    let twin = values.read_resource_topology_placements(2, None)?;
    assert_eq!(
        twin.loadout.ok_or("selected twin")?.record_index(),
        2,
        "GUID alias"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            values.read_resource_topology_placements(2, Some(&cancel)),
            Err(p4kx_export::CatalogError::Cancelled)
        ),
        "cancel before resolution"
    );
    Ok(())
}

#[test]
fn scoped_topology_matches_all_three_canonical_tables_and_markers() -> TestResult {
    for source in [
        fixture::GraphSource::Database,
        fixture::GraphSource::Vehicle,
    ] {
        let (_directory, archive) = fixture::graph_archive_for(source)?;
        let catalog = catalog_from(&archive)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        for record in [0, 3] {
            let snapshot = parsed.read_resource_topology_placements(record, None)?;
            assert_eq!(
                snapshot.root_state,
                ResourceTopologyRootState::Resolved,
                "the query admits the exact physical Ship Record"
            );
            assert_eq!(
                snapshot
                    .loadout
                    .as_ref()
                    .map(p4kx_export::catalog_queries::equipment::Loadout::record_index),
                Some(record),
                "the snapshot retains its own root and ordered canonical Loadout"
            );
            check_placement_parity(&snapshot, &catalog, record)?;
            if record == 0 {
                check_host_dependencies(&snapshot)?;
            }
        }
        proof::closure(&catalog)?;
    }
    Ok(())
}

fn check_placement_parity(
    snapshot: &ResourceTopologyPlacementSnapshot,
    catalog: &Value,
    record: u32,
) -> TestResult {
    let placements = serde_json::to_value(&snapshot.placements)?;
    assert_marker_inventory(&snapshot.source_inventory);
    for (table, root_path) in [
        ("resourceNetworkNodes", "/position/loadoutRecordIndex"),
        ("resourceNetworkLinkBindings", "/context/loadoutRecordIndex"),
        ("roomAssociationBindings", "/context/loadoutRecordIndex"),
    ] {
        let original = proof::at(catalog, &format!("/placements/{table}"))?;
        let scoped = proof::at(&placements, &format!("/{table}"))?;
        assert_eq!(
            proof::at(scoped, "/availability")?,
            proof::at(original, "/availability")?,
            "availability comes from the same declaration source types for {table}"
        );
        let selected: Vec<_> = proof::rows(original, "/rows")?
            .iter()
            .filter(|row| row.pointer(root_path).and_then(Value::as_u64) == Some(u64::from(record)))
            .collect();
        let mut expected = serde_json::to_value(selected)?;
        project_full_value(&mut expected)?;
        assert_eq!(
            proof::at(scoped, "/rows")?,
            &expected,
            "every {table} row retains its ordered physical identity and local markers"
        );
    }
    Ok(())
}

fn check_host_dependencies(snapshot: &ResourceTopologyPlacementSnapshot) -> TestResult {
    let reached = &snapshot.declaration_dependencies;
    let docked: Vec<_> = reached
        .iter()
        .filter(|dependency| dependency.record_index == 3)
        .map(|dependency| dependency.role)
        .collect();
    assert_eq!(
        docked,
        [ResourceTopologyDependencyRole::ResourceComponents],
        "the host reads resources on the docked target without walking its declaring context"
    );
    let relay_links = reached.iter().filter(|dependency| {
        dependency.record_index == 1
            && dependency.role == ResourceTopologyDependencyRole::LinkDeclarations
    });
    assert_eq!(
        relay_links.count(),
        1,
        "both installed relay instances reuse the same physical declaration reads"
    );
    let root = snapshot.loadout.as_ref().ok_or("selected host")?;
    let position = snapshot
        .placements
        .resource_network_nodes()
        .rows
        .iter()
        .find(|node| {
            node.vehicle_boundary()
                .and_then(p4kx_extraction::SourcedValue::value)
                == Some(&true)
        })
        .ok_or("positive authored docked attachment")?
        .position();
    assert_eq!(
        position.loadout_record_index(),
        root.record_index(),
        "the docked attachment node has the host's physical address"
    );
    Ok(())
}

#[test]
fn scoped_topology_distinguishes_unselected_roots_and_repeated_guids() -> TestResult {
    let database = fixture::physical_identity_database();
    let (_directory, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let catalog = catalog_from(&archive)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    for (index, expected) in [
        (0, ResourceTopologyRootState::NotAdmitted),
        (u32::MAX, ResourceTopologyRootState::MissingRecord),
    ] {
        let snapshot = session.read_resource_topology_placements(index, None)?;
        assert_marker_inventory(&snapshot.source_inventory);
        assert_eq!(
            snapshot.root_state, expected,
            "the physical root selection is explicit"
        );
        assert_eq!(
            snapshot.placements.resource_network_nodes().rows.len(),
            0,
            "an unselected physical Record emits no placements"
        );
        assert_eq!(
            snapshot.declaration_dependencies.len(),
            0,
            "an unselected root requires no declaration reads"
        );
    }
    let snapshot = session.read_resource_topology_placements(2, None)?;
    assert_eq!(
        snapshot.root_state,
        ResourceTopologyRootState::Resolved,
        "selection resolves the exact same-GUID twin"
    );
    assert!(
        snapshot
            .declaration_dependencies
            .iter()
            .all(|source| source.record_index == 2),
        "the earlier Item and same-GUID twin are outside the projected source roles"
    );
    check_placement_parity(&snapshot, &catalog, 2)?;
    proof::closure(&catalog)
}

#[test]
fn scoped_topology_distinguishes_empty_and_unreadable_ship_roots() -> TestResult {
    let database = fixture::entity_schema()
        .record(
            TestEntity::new(
                0x1166_0050,
                "FixtureEmptyTopology",
                "libs/foundry/records/entities/spaceships/fixture_empty_topology.xml",
            )
            .vehicle("", "")
            .record(),
        )
        .record(
            TestEntity::new(
                0x1166_0051,
                "FixtureUnreadableTopology",
                "libs/foundry/records/entities/spaceships/fixture_unreadable_topology.xml",
            )
            .vehicle("", "")
            .record()
            .with_instance_index(u16::MAX),
        );
    let (_directory, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let snapshot = read_resource_topology_placements(&archive, 0, None)?;
    assert_eq!(
        snapshot.root_state,
        ResourceTopologyRootState::Resolved,
        "an admitted Ship with a complete empty graph still has a physical root"
    );
    assert_eq!(
        snapshot
            .loadout
            .as_ref()
            .ok_or("selected empty Ship")?
            .ports()
            .len(),
        0,
        "the canonical root retains its empty resolved port inventory"
    );
    assert_eq!(
        snapshot.placements.resource_network_nodes().rows.len(),
        0,
        "an empty root has no manufactured node"
    );
    assert!(
        snapshot
            .declaration_dependencies
            .iter()
            .all(|source| source.state
                == p4kx_export::catalog_queries::equipment::AlignmentDependencyState::Complete),
        "the absence of links, rooms and resources was read completely"
    );
    check_ship_root_values(&archive)
}

fn check_ship_root_values(archive: &Archive) -> TestResult {
    let session = CatalogQuerySession::open(archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let empty = values.read_resource_topology_placements(0, None)?;
    assert_eq!(
        empty.root_state,
        ResourceTopologyRootState::Resolved,
        "empty Ship"
    );
    assert!(empty.resolution_error.is_none(), "readable root");
    assert!(
        empty.loadout.ok_or("empty Ship")?.ports().is_empty(),
        "empty ports"
    );
    assert!(empty.declaration_failures.is_empty(), "empty declarations");
    let broken = values.read_resource_topology_placements(1, None)?;
    assert_eq!(
        broken.root_state,
        ResourceTopologyRootState::ResolutionUnavailable,
        "admitted Ship"
    );
    assert!(
        matches!(
            broken.resolution_error,
            Some(LoadoutError::UnreadableRecord { .. })
        ),
        "unreadable Ship"
    );
    assert_eq!(broken.selection.incomplete_fields, [1], "physical root");
    assert!(broken.loadout.is_none(), "failed resolution has no row");
    assert!(
        broken.declaration_failures.is_empty(),
        "no declarations reached"
    );
    assert!(
        matches!(broken.evidence, EvidenceStatus::Unassessed),
        "failure status"
    );
    Ok(())
}
