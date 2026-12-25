// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::starmap::{self, StarmapObjectPlacementStatus as Status};
use p4kx_export::catalog_queries::{ArchiveValuesOnly, CatalogRecordSelection as Selection};
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_extraction::{Archive, CancelToken, EvidenceStatus, SourceValueState};
use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry};
use tempfile::TempDir;

use super::{CONFLICT, CONFLICT_INDEX, FIRST_INDEX, OUTSIDE_PU_INDEX, RETAINED, TestResult};
use crate::sdk_marker_values;

const BUDGET: StarmapTraversalBudget = StarmapTraversalBudget::new();
const TILE: &str = "ObjectContainers/PU/Starchitect/Tile/Tile.socpak";

#[test]
fn values_preserve_physical_aliases_ambiguity_and_absence() -> TestResult {
    let (_directory, archive) = super::open_fixture(true)?;
    let view = ArchiveValuesOnly::new(&archive);
    let all = view.read_starmap_object_placements(Selection::All, BUDGET, None)?;
    assert!(
        matches!(all.evidence, EvidenceStatus::Unassessed),
        "batch policy"
    );
    let walk = all.traversal.ok_or("expected the common traversal")?;
    assert!(
        matches!(walk.evidence, EvidenceStatus::Unassessed),
        "walk policy"
    );
    assert_eq!(walk.systems, 2, "both clear and encrypted systems");
    let statuses: Vec<_> = all.rows.iter().map(|owner| owner.status).collect();
    assert_eq!(
        statuses,
        [
            Status::Placed,
            Status::Placed,
            Status::Ambiguous,
            Status::Unplaced
        ],
        "physical aliases, conflicting routes and unplaced owners"
    );
    let checked = starmap::read_starmap_object_placements(&archive, Selection::All, BUDGET, None)?;
    assert!(
        checked.is_complete(),
        "checked policy remains local to the ordinary call"
    );
    let expected: Vec<_> = checked.rows.iter().map(|owner| &owner.row).collect();
    let actual: Vec<_> = all.rows.iter().map(|owner| &owner.row).collect();
    sdk_marker_values::check(&expected, &actual)?;
    let guid = actual
        .first()
        .and_then(|row| row.object_guid().value())
        .ok_or("placed GUID")?;
    let aliases = view.read_starmap_object_placements(Selection::Guid(guid.get()), BUDGET, None)?;
    let indices: Vec<_> = aliases
        .rows
        .iter()
        .map(|owner| owner.row.object_record_index().value().copied())
        .collect();
    assert_eq!(
        indices,
        [Some(FIRST_INDEX), Some(super::DUPLICATE_INDEX)],
        "both aliases"
    );
    Ok(())
}

#[test]
fn selected_object_values_preserve_status_and_skip_unneeded_traversal() -> TestResult {
    let (_directory, archive) = super::open_fixture(true)?;
    let view = ArchiveValuesOnly::new(&archive);
    for index in [
        FIRST_INDEX,
        CONFLICT_INDEX,
        super::UNPLACED_INDEX,
        OUTSIDE_PU_INDEX,
    ] {
        let value = view.read_starmap_object_placement(index, BUDGET, None)?;
        let checked = super::query(&archive, index)?;
        assert_eq!(value.record_index, index, "the requested physical index");
        assert!(
            matches!(value.evidence, EvidenceStatus::Unassessed),
            "single policy"
        );
        assert_eq!(value.status, checked.status, "owner status for {index}");
        assert_eq!(
            value.traversal.is_some(),
            index != OUTSIDE_PU_INDEX,
            "traversal for {index}"
        );
        sdk_marker_values::check(&checked.rows, &value.rows)?;
    }
    Ok(())
}

#[test]
fn failed_or_truncated_routes_withhold_all_values() -> TestResult {
    let (_directory, archive) = super::open_fixture(false)?;
    let view = ArchiveValuesOnly::new(&archive);
    let failed = view.read_starmap_object_placement(FIRST_INDEX, BUDGET, None)?;
    assert_eq!(failed.status, Status::Unavailable, "one unreadable system");
    assert!(
        failed.rows.is_empty(),
        "a discovered placement may be contradicted"
    );
    let observed = failed.traversal.ok_or("expected failed system traversal")?;
    assert_eq!(
        observed.unreadable_containers, 1,
        "failed system occurrence"
    );
    assert!(observed.descriptor_failure, "failed descriptor read");
    assert!(
        observed.routes_interrupted,
        "corrupt root interrupts the route"
    );

    let (_directory, archive) = super::open_fixture(true)?;
    let view = ArchiveValuesOnly::new(&archive);
    for budget in [
        BUDGET.with_source_children(0),
        BUDGET.with_placed_children_per_system(1),
    ] {
        let batch = view.read_starmap_object_placements(Selection::All, budget, None)?;
        assert!(batch.rows.is_empty(), "no placements after truncation");
        let observed = batch.traversal.ok_or("expected a truncated walk")?;
        assert!(observed.routes_interrupted, "budget stops a route");
        assert!(observed.malformed_children > 0, "stopped Child operations");
        let one = view.read_starmap_object_placement(FIRST_INDEX, budget, None)?;
        assert_eq!(one.status, Status::Unavailable, "truncated selection");
        assert!(one.rows.is_empty(), "no partial selected row");
    }
    Ok(())
}

#[test]
fn object_values_keep_external_radius_states_and_nested_positions() -> TestResult {
    for (entities, state) in [
        (
            r#"<Entity planetRadius="123.5"/>"#,
            SourceValueState::Present,
        ),
        ("<Entity/>", SourceValueState::Absent),
        (r#"<Entity planetRadius="NaN"/>"#, SourceValueState::Invalid),
        (
            r#"<Entity planetRadius="1"/><Entity planetRadius="2"/>"#,
            SourceValueState::Invalid,
        ),
    ] {
        let (_directory, archive) = external(TILE, Some(entities))?;
        let view = ArchiveValuesOnly::new(&archive);
        let parent = view.read_starmap_object_placement(FIRST_INDEX, BUDGET, None)?;
        let [row] = parent.rows.as_slice() else {
            return Err("expected one placed parent".into());
        };
        assert_eq!(
            row.planet_radius().state(),
            state,
            "terrain state for {entities}"
        );
        if state == SourceValueState::Present {
            assert_eq!(row.planet_radius().value(), Some(&123.5), "authored metres");
        }
        let checked = super::query(&archive, FIRST_INDEX)?;
        sdk_marker_values::check(&checked.rows, &parent.rows)?;
        let nested = view.read_starmap_object_placement(CONFLICT_INDEX, BUDGET, None)?;
        let [child] = nested.rows.as_slice() else {
            return Err("expected one nested placement".into());
        };
        assert_eq!(
            child.placed_under_guid().value(),
            row.object_guid().value(),
            "parent GUID"
        );
        assert_eq!(
            child.position().value(),
            Some(&[11.0, 0.0, 0.0]),
            "composed position"
        );
        assert_eq!(
            child.planet_radius().state(),
            SourceValueState::Absent,
            "no inherited radius"
        );
    }
    Ok(())
}

#[test]
fn object_values_distinguish_missing_and_unsupported_external_targets() -> TestResult {
    for (path, status) in [(TILE, Status::Placed), ("../missing", Status::Unavailable)] {
        let (_directory, archive) = external(path, None)?;
        let view = ArchiveValuesOnly::new(&archive);
        let value = view.read_starmap_object_placement(FIRST_INDEX, BUDGET, None)?;
        let checked = super::query(&archive, FIRST_INDEX)?;
        assert_eq!(checked.status, status, "physical selector {path}");
        assert_eq!(value.status, status, "values selector {path}");
        let observed = value.traversal.ok_or("missing target walk")?;
        assert_eq!(observed.missing_containers, 1, "one missing occurrence");
        sdk_marker_values::check(&checked.rows, &value.rows)?;
    }
    Ok(())
}

#[test]
fn object_values_share_the_source_budget_in_physical_root_order() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let missing = format!(r#"<Child external="1" name="{TILE}" pos="0,0,0"/>"#);
    let inline = r#"<Child pos="0,0,0"/>"#;
    for (first, second, expected) in [(missing.as_str(), inline, 1), (inline, missing.as_str(), 0)]
    {
        let mut builder =
            ArchiveBuilder::new().entry(TestEntry::stored("Data/Game2.dcb", super::database()));
        for (system, child) in [("beta", first), ("alpha", second)] {
            let xml = format!(
                "<ObjectContainer><ChildObjectContainers>{child}\
                 </ChildObjectContainers></ObjectContainer>"
            );
            builder = builder.entry(TestEntry::stored(
                format!("Data/ObjectContainers/PU/system/{system}/{system}system.socpak"),
                descriptor(&format!("{system}system.xml"), xml),
            ));
        }
        builder.write_to(&path)?;
        let archive = Archive::open(&path)?;
        let budget = BUDGET.with_source_children(1);
        let checked =
            starmap::read_starmap_object_placements(&archive, Selection::All, budget, None)?;
        let plain = ArchiveValuesOnly::new(&archive).read_starmap_object_placements(
            Selection::All,
            budget,
            None,
        )?;
        assert!(
            checked.rows.is_empty() && plain.rows.is_empty(),
            "truncated walks"
        );
        let control = checked.traversal.ok_or("checked walk")?;
        let values = plain.traversal.ok_or("unassessed walk")?;
        assert_eq!(
            control.verified_missing_containers + control.unverified_missing_containers,
            expected,
            "first physical root wins the checked budget"
        );
        assert_eq!(values.missing_containers, expected, "same winning root");
        assert!(values.malformed_children > 0, "second root stopped");
        assert_eq!(
            values.malformed_children, control.malformed_children,
            "same quota"
        );
    }
    Ok(())
}

#[test]
fn object_values_propagate_unreadable_dataforge() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", b"broken DataForge"))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let view = ArchiveValuesOnly::new(&archive);
    let result = view.read_starmap_object_placements(Selection::All, BUDGET, None);
    assert!(
        matches!(
            result,
            Err(CatalogError::DataForge(_) | CatalogError::Load(_))
        ),
        "DataForge errors cannot become empty selections"
    );
    Ok(())
}

#[test]
fn object_values_reject_cancellation_and_changed_builds() -> TestResult {
    let (directory, archive) = super::open_fixture(true)?;
    let view = ArchiveValuesOnly::new(&archive);
    let cancel = CancelToken::new();
    cancel.cancel();
    let rejected = view.read_starmap_object_placement(FIRST_INDEX, BUDGET, Some(&cancel));
    assert!(
        matches!(rejected, Err(CatalogError::Cancelled)),
        "pre-cancellation"
    );
    p4kx_testkit::write_build_manifest(directory.path(), "test-main", "5.0.0", "12345", "fixture")?;
    let changed = view.read_starmap_object_placements(Selection::All, BUDGET, None);
    assert!(
        matches!(changed, Err(CatalogError::ArchiveChanged(_))),
        "Archive watch"
    );
    Ok(())
}

#[test]
fn corrupt_tile_remains_visible_when_no_child_is_placed() -> TestResult {
    let (_folder, input) = external_payload(TILE, Some(b"broken container".to_vec()))?;
    let view = ArchiveValuesOnly::new(&input);
    let budget = BUDGET.with_placed_children_per_system(0);
    let batch = view.read_starmap_object_placements(Selection::All, budget, None)?;
    assert!(batch.rows.is_empty(), "failed route cannot authorize a row");
    let observed = batch.traversal.ok_or("expected descriptor traversal")?;
    assert!(
        observed.descriptor_failure,
        "broken tile was read before placement"
    );
    assert!(observed.routes_interrupted, "failed route remains visible");
    Ok(())
}

fn external(target: &str, entities: Option<&str>) -> TestResult<(TempDir, Archive)> {
    let payload = entities.map(|entities| {
        let tile = format!(
            r#"<ObjectContainer><ExposedEntities>{entities}</ExposedEntities>
            <ChildObjectContainers>
            <Child pos="1,0,0" starMapRecord="00000000-0000-0000-0000-{CONFLICT:012x}"/>
            </ChildObjectContainers></ObjectContainer>"#
        );
        descriptor("tile.xml", tile)
    });
    external_payload(target, payload)
}

fn external_payload(target: &str, payload: Option<Vec<u8>>) -> TestResult<(TempDir, Archive)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let root = format!(
        r#"<ObjectContainer><ChildObjectContainers>
        <Child pos="10,0,0" external="1" name="{target}"
          starMapRecord="00000000-0000-0000-0000-{RETAINED:012x}"/>
        </ChildObjectContainers></ObjectContainer>"#
    );
    let mut builder = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", super::database()))
        .entry(TestEntry::stored(
            "Data/ObjectContainers/PU/system/alpha/alphasystem.socpak",
            descriptor("alphasystem.xml", root),
        ));
    if let Some(payload) = payload {
        builder = builder.entry(TestEntry::stored(format!("Data/{TILE}"), payload));
    }
    builder.write_to(&path)?;
    Ok((directory, Archive::open(path)?))
}

fn descriptor(name: &str, xml: String) -> Vec<u8> {
    TestContainer::new()
        .entry(TestEntry::stored(name, xml.into_bytes()))
        .build()
}
