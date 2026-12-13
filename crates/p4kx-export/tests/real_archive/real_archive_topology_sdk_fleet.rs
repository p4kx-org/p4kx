// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::{Duration, Instant};

use p4kx_export::catalog_queries::equipment::resource_topology::{
    PlacementTable, ResourceTopologyDependencyRole,
};
use p4kx_export::catalog_queries::equipment::{LoadoutOwnerKind, LoadoutOwnerSelection};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Guid};
use serde::Serialize;

use super::TestResult;
use crate::real_archive_catalog_table_parity::{
    OrderedPlacementEvidence, placement_scope, require_marker_inventory,
};
use crate::real_archive_scoped_equipment_sdk::component_family_parity;
use crate::real_archive_verification::print_line;

const PATHS: [&str; 3] = [
    "/placements/resourceNetworkNodes",
    "/placements/resourceNetworkLinkBindings",
    "/placements/roomAssociationBindings",
];
const REPORT_INTERVAL: Duration = Duration::from_mins(1);

type Evidence = OrderedPlacementEvidence<3>;

#[test]
#[ignore = "same Build: configure the complete Normal Full producer and revision"]
fn installed_all_topology_placements_match_complete_catalog() -> TestResult {
    placement_scope::compare(PATHS, read, "topology", "topologyAllExpected")
}

#[test]
#[ignore = "isolated SDK query: configure the matching Build and verified topology claim"]
fn installed_all_topology_placements_cold_query() -> TestResult {
    placement_scope::cold(
        |archive| Ok(read(archive)?.claim()),
        "P4KX_TOPOLOGY_ALL_EXPECTED",
        "topologyAllObserved",
    )
}

fn read(archive: &Archive) -> TestResult<Evidence> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let roots = ship_roots(archive, &parsed)?;
    let mut evidence = Evidence::new()?;
    let mut progress = Instant::now();
    for (ordinal, root) in roots.iter().enumerate() {
        append_ship(archive, &parsed, root, &mut evidence)
            .map_err(|error| format!("topology root {}: {error}", root.index))?;
        if progress.elapsed() >= REPORT_INTERVAL {
            print_line(&format!(
                "Topology SDK processed {}/{} roots",
                ordinal + 1,
                roots.len()
            ));
            progress = Instant::now();
        }
    }
    print_line(&format!("Complete topology SDK roots={}", roots.len()));
    Ok(evidence)
}

fn append_ship(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    root: &ShipRoot,
    evidence: &mut Evidence,
) -> TestResult {
    let snapshot = parsed.read_resource_topology_placements(root.index, None)?;
    super::check_selection(archive, root.index, &snapshot)?;
    let loadout = snapshot
        .loadout
        .as_ref()
        .ok_or("missing topology Loadout")?;
    if loadout.entity_guid() != root.guid
        || loadout.entity_kind() != LoadoutOwnerKind::Ship
        || loadout.issues() != root.issues
    {
        return Err("topology Loadout identity or issues differ from the Ship visit".into());
    }
    check_roles(
        snapshot
            .declaration_dependencies
            .iter()
            .filter(|dependency| dependency.record_index == root.index)
            .map(|dependency| dependency.role),
    )?;
    evidence.ship_root(root.index)?;
    let placements = &snapshot.placements;
    append(
        evidence,
        0,
        root.index,
        &placements.resource_network_nodes(),
        |row| row.position().loadout_record_index(),
    )?;
    append(
        evidence,
        1,
        root.index,
        &placements.resource_network_link_bindings(),
        |row| row.context().loadout_record_index(),
    )?;
    append(
        evidence,
        2,
        root.index,
        &placements.room_association_bindings(),
        |row| row.context().loadout_record_index(),
    )?;
    Ok(())
}

struct ShipRoot {
    index: u32,
    guid: Guid,
    issues: Vec<&'static str>,
}

// Ship admission includes validated exosuits outside the ordinary ship path prefixes.
fn ship_roots(archive: &Archive, parsed: &ParsedCatalogQueries<'_>) -> TestResult<Vec<ShipRoot>> {
    let mut roots = Vec::new();
    let mut reported = Vec::new();
    let mut previous = None;
    let summary =
        parsed.visit_loadout_owners(LoadoutOwnerSelection::Ships, None, |owner| -> TestResult {
            require_marker_inventory(&owner.source_inventory)?;
            let key = (owner.entity_guid.to_string(), owner.record_index);
            if previous.as_ref().is_some_and(|last| last >= &key) {
                return Err("duplicate or unordered physical Ship Loadout root".into());
            }
            previous = Some(key);
            let row = owner
                .row
                .as_ref()
                .ok_or("an admitted Ship lacks its Loadout")?;
            if owner.entity_kind != LoadoutOwnerKind::Ship
                || row.entity_kind() != owner.entity_kind
                || row.entity_guid() != owner.entity_guid
                || row.source_record_index().value() != Some(&owner.record_index)
                || row.record_index() != owner.record_index
                || !owner.dependencies.is_complete()
            {
                return Err("incomplete or mismatched Ship Loadout owner".into());
            }
            if !row.issues().is_empty() {
                reported.push(owner.record_index);
            }
            roots.push(ShipRoot {
                index: owner.record_index,
                guid: owner.entity_guid,
                issues: row.issues().to_vec(),
            });
            Ok(())
        })?;
    reported.sort_unstable();
    component_family_parity::require_reported_fields(
        "/loadouts",
        summary.availability,
        summary.row_count,
        &summary.coverage,
        &reported,
    )?;
    if roots.is_empty()
        || summary.build.is_none()
        || summary.build.as_ref() != archive.build()
        || summary.owner_count != roots.len()
        || summary.row_count != roots.len()
        || !summary.missing_record_indices.is_empty()
        || !summary.dependencies_complete
    {
        return Err("incomplete Ship Loadout root enumeration".into());
    }
    Ok(roots)
}

fn check_roles(mut roles: impl Iterator<Item = ResourceTopologyDependencyRole>) -> TestResult {
    use ResourceTopologyDependencyRole::{LinkDeclarations, ResourceComponents, RoomDeclarations};

    let observed = [roles.next(), roles.next(), roles.next()];
    if roles.next().is_some()
        || ![ResourceComponents, LinkDeclarations, RoomDeclarations]
            .into_iter()
            .all(|role| observed.contains(&Some(role)))
    {
        return Err("missing or duplicate topology root declaration roles".into());
    }
    Ok(())
}

fn append<Row: Serialize>(
    evidence: &mut Evidence,
    table: usize,
    root: u32,
    placement: &PlacementTable<'_, Row>,
    owner: impl Fn(&Row) -> u32,
) -> TestResult {
    if !matches!(placement.availability, DatasetAvailability::Available) {
        return Err(format!("unavailable topology table {table} at root {root}").into());
    }
    for row in placement.rows {
        if owner(row) != root {
            return Err(
                format!("topology table {table} contains a row outside root {root}").into(),
            );
        }
        evidence.append(table, row)?;
    }
    Ok(())
}

#[test]
fn requires_the_original_declaration_roles_even_for_an_empty_ship() -> TestResult {
    use ResourceTopologyDependencyRole::{LinkDeclarations, ResourceComponents, RoomDeclarations};

    check_roles([RoomDeclarations, LinkDeclarations, ResourceComponents].into_iter())?;
    for invalid in [
        vec![],
        vec![ResourceComponents, LinkDeclarations],
        vec![ResourceComponents, RoomDeclarations, RoomDeclarations],
    ] {
        assert!(
            check_roles(invalid.into_iter()).is_err(),
            "incomplete root declarations"
        );
    }
    Ok(())
}

#[test]
fn distinguishes_empty_physical_roots_and_rejects_cross_root_rows() -> TestResult {
    let mut evidence = Evidence::new()?;
    let empty = evidence.claim();
    evidence.ship_root(4)?;
    let table = |availability, rows| PlacementTable { availability, rows };
    append(
        &mut evidence,
        0,
        4,
        &table(DatasetAvailability::Available, &[]),
        |row: &u32| *row,
    )?;
    assert_ne!(
        empty,
        evidence.claim(),
        "an empty Ship must affect the root proof"
    );
    assert!(
        append(
            &mut evidence,
            0,
            4,
            &table(DatasetAvailability::Unavailable, &[]),
            |row| *row
        )
        .is_err(),
        "an unavailable declaration cannot establish an empty table"
    );
    assert!(
        append(
            &mut evidence,
            0,
            4,
            &table(DatasetAvailability::Available, &[5]),
            |row| *row
        )
        .is_err(),
        "a placement cannot migrate to another Ship"
    );
    Ok(())
}
