// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourceUseRole;
use p4kx_testkit::{TestElement, TestEntry};
use serde_json::{Value, json};

use super::{
    Limits, PlacementScope, Placements, assert_field_sources, container, external, location,
    member, open, placement_rows, read, root, text_of, with_entry_capture,
};

const MARKER: &str = "EntityComponentNavPointMetadata";
const FILE: &str = "root/MeTaDaTa/7/entitycomponentnavpointmetadata.xml";

fn marked(guid: &str) -> TestElement {
    location(guid, &text_of(12))
        .child(TestElement::new("InstanceMetadata").child(TestElement::new(MARKER)))
}

fn point(guid: &str, area: &str, target: &str) -> TestElement {
    TestElement::new(MARKER).child(
        TestElement::new("Entity").attribute("CryGUID", guid).child(
            TestElement::new("NavPoint")
                .attribute("ActionAreaId", area)
                .attribute("StarMapRecordGUID", target)
                .attribute("Permanent", "1")
                .child(
                    TestElement::new("LocationName")
                        .child(TestElement::new("name").attribute("hash", "4294967295"))
                        .child(TestElement::new("name").attribute("hash", "broken")),
                ),
        ),
    )
}

fn linked_fixture(folder: &std::path::Path) -> (p4kx_extraction::Archive, String, String) {
    let id = text_of(1);
    let target = text_of(2);
    let other = text_of(3);
    let descriptor = root(vec![
        marked(&id),
        location(&other, &text_of(4)),
        external("second"),
    ]);
    let archive = open(
        folder,
        vec![
            container(
                "tsystem",
                &descriptor,
                [
                    TestEntry::stored(FILE, point(&id, &id, &target).to_xml().as_bytes()),
                    member(
                        "wrong/entitycomponentnavpointmetadata.xml",
                        &point(&id, &id, &target),
                    ),
                ],
            )
            .encrypted(),
            container("second", &root(vec![marked(&id)]), []),
        ],
    );
    (archive, id, target)
}

#[test]
fn placement_values_skip_optional_entry_observations_across_external_routes() {
    use crate::catalog_queries::ArchiveValuesOnly;
    use crate::catalog_queries::starmap::ContainerPlacementSelection;
    use crate::catalog_read::original::EntryCapture;

    let dir = tempfile::tempdir().expect("directory");
    let (archive, _, target) = linked_fixture(dir.path());
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("one worker for the observation counter");
    pool.install(|| {
        let before = EntryCapture::optional_observation_count();
        let view = ArchiveValuesOnly::new(&archive);
        let inventory = view.read_container_system_roots(None).expect("roots");
        let entry = inventory.roots[0].selected_entry().expect("one root");
        let selection = ContainerPlacementSelection::SystemRoot(entry.entry_index());
        let containers = view
            .read_container_placements(selection, Limits::new(), None)
            .expect("external container");
        assert_eq!(containers.container_instances.len(), 2);
        let placements = view
            .read_location_instances(selection, Limits::new(), None)
            .expect("location placements");
        assert_eq!(placements.location_instances.len(), 3);
        assert_target(&placements.location_instances[0], &target, None);
        assert_eq!(EntryCapture::optional_observation_count(), before);
        assert_marker_query(&archive, &target);
        assert!(EntryCapture::optional_observation_count() > before);
    });
}

#[test]
fn keyed_companions_keep_routes_and_exact_sources() {
    let dir = tempfile::tempdir().expect("directory");
    let (archive, id, target) = linked_fixture(dir.path());
    let (mut placements, sources) = with_entry_capture(&archive, |capture| {
        let placements =
            Placements::read(&archive, None, capture, PlacementScope::RecordSelection)?;
        Ok((placements, capture.source_uses().clone()))
    })
    .expect("sourced placements");
    let rows = placement_rows(&mut placements);
    assert_eq!(rows.len(), 3);
    assert_marker_query(&archive, &target);
    let nav = &rows[0]["declaration"]["navigation"];
    assert_eq!(nav["status"]["value"], "matched");
    assert_eq!(nav["markerCount"]["value"], 1);
    let candidate = &nav["candidates"]["value"][0];
    assert_eq!(candidate["entityGuid"]["value"], id);
    assert_eq!(candidate["actionAreaId"]["value"], id);
    assert_eq!(candidate["starMapRecordGuid"]["value"], target);
    assert_eq!(candidate["permanent"]["value"], true);
    assert_eq!(candidate["nameHashes"]["value"][0]["value"], u32::MAX);
    assert_eq!(candidate["nameHashes"]["value"][1]["state"], "invalid");
    assert_field_sources(
        &sources,
        &candidate["starMapRecordGuid"],
        &[(FILE, "@StarMapRecordGUID", SourceUseRole::Conversion)],
    );
    assert_field_sources(
        &sources,
        &nav["status"],
        &[
            ("tsystem.xml", "@guid", SourceUseRole::Selector),
            (FILE, "@CryGUID", SourceUseRole::Selector),
        ],
    );
    assert_eq!(
        rows[1]["declaration"]["navigation"]["status"]["value"],
        "undeclared"
    );
    assert_eq!(
        rows[2]["declaration"]["navigation"]["status"]["value"],
        "missing"
    );
}

fn assert_marker_query(archive: &p4kx_extraction::Archive, target: &str) {
    use crate::catalog_queries::starmap::{
        ContainerPlacementSelection, read_container_system_roots, read_location_instances,
    };

    let inventory = read_container_system_roots(archive, None).expect("roots");
    let entry = inventory.roots[0].selected_entry().expect("one root");
    let snapshot = read_location_instances(
        archive,
        ContainerPlacementSelection::SystemRoot(entry.entry_index()),
        Limits::new(),
        None,
    )
    .expect("marker placements");
    assert_target(&snapshot.location_instances[0], target, Some(true));
}

fn assert_target(
    location: &crate::catalog_queries::starmap::LocationInstance,
    target: &str,
    encrypted: Option<bool>,
) {
    let point = location
        .declaration()
        .navigation()
        .and_then(|link| link.matched())
        .expect("one direct point");
    assert_eq!(
        point.star_map_record_guid.value().expect("target").get(),
        target.parse().expect("GUID")
    );
    assert_eq!(
        point
            .star_map_record_guid
            .origin()
            .contains_encrypted_source(),
        encrypted,
        "outer container marker"
    );
}

#[test]
fn ancestry_preserves_exact_cluster_and_sector_and_reports_filtered_parents() {
    use crate::catalog_queries::starmap::{LocationChainStatus, LocationHierarchy};

    let dir = tempfile::tempdir().expect("directory");
    let cluster = TestElement::new("Child")
        .attribute("locationType", "2")
        .child(TestElement::new("ChildObjectContainers").child(marked(&text_of(1))));
    let sector = TestElement::new("Child")
        .attribute("locationType", "1")
        .child(TestElement::new("ChildObjectContainers").child(cluster));
    let mut placements = read(
        dir.path(),
        vec![container("tsystem", &root(vec![sector]), [])],
        Limits::default(),
    );
    let rows = placements.take_locations().rows;
    let [_, _, mission] = rows.as_slice() else {
        panic!("sector, cluster and mission")
    };
    let chain = LocationHierarchy::new(&rows).ancestors(mission);
    assert_eq!(chain.status, LocationChainStatus::Complete);
    assert_eq!(
        chain
            .rows
            .iter()
            .map(|row| row.declaration().location_type().value().copied())
            .collect::<Vec<_>>(),
        [Some(2), Some(1)]
    );
    let partial = LocationHierarchy::new(&rows[1..]).ancestors(mission);
    assert_eq!(partial.status, LocationChainStatus::Missing);
    assert_eq!(partial.rows.len(), 1);
}

#[test]
fn truncated_descriptors_cannot_prove_uniqueness() {
    let dir = tempfile::tempdir().expect("directory");
    let id = text_of(1);
    let descriptor = root(vec![marked(&id), marked(&id)]);
    let mut placements = read(
        dir.path(),
        vec![container(
            "tsystem",
            &descriptor,
            [member(FILE, &point(&id, &id, &text_of(2)))],
        )],
        Limits::new().with_source_children(1),
    );
    let rows = placement_rows(&mut placements);
    assert_eq!(
        rows[0]["declaration"]["navigation"]["status"]["value"],
        "incomplete"
    );
}

fn bindings(children: Vec<TestElement>, files: Vec<TestEntry>) -> Vec<Value> {
    let dir = tempfile::tempdir().expect("directory");
    let mut placements = read(
        dir.path(),
        vec![container("tsystem", &root(children), files)],
        Limits::default(),
    );
    placement_rows(&mut placements)
        .into_iter()
        .map(|mut row| row["declaration"]["navigation"].take())
        .collect()
}

#[test]
fn untyped_children_can_share_an_owner_but_never_create_location_rows() {
    let id = text_of(1);
    let target = text_of(2);
    let untyped = || TestElement::new("Child").attribute("guid", &id);
    for children in [vec![untyped(), marked(&id)], vec![marked(&id), untyped()]] {
        let rows = bindings(children, vec![member(FILE, &point(&id, &id, &target))]);
        let [row] = rows.as_slice() else {
            panic!("only the typed location has a navigation row")
        };
        assert_eq!(row["status"]["value"], "ambiguous");
        assert_eq!(row["inventoryComplete"], true);
        assert_eq!(row["candidates"]["value"][0]["entityGuid"]["value"], id);
        assert_eq!(
            row["candidates"]["value"][0]["starMapRecordGuid"]["value"],
            target
        );
    }
}

#[test]
fn conflicts_and_duplicates_never_select_a_winner() {
    let id = text_of(1);
    let other = text_of(2);
    let target = text_of(3);
    let valid = point(&id, &id, &target);
    let rows = bindings(
        vec![marked(&id)],
        vec![
            member(FILE, &valid),
            member(
                "metadata/8/EntityComponentNavPointMetadata.xml",
                &point(&id, &other, &target),
            ),
        ],
    );
    assert_eq!(rows[0]["status"]["value"], "ambiguous");
    assert_eq!(
        rows[0]["candidates"]["value"]
            .as_array()
            .expect("candidates")
            .len(),
        2
    );
    for row in bindings(vec![marked(&id), marked(&id)], vec![member(FILE, &valid)]) {
        assert_eq!(row["status"]["value"], "ambiguous");
    }
    let conflict = bindings(
        vec![marked(&id)],
        vec![member(FILE, &point(&id, &other, &target))],
    );
    assert_eq!(conflict[0]["status"]["value"], "conflicting");
    assert_eq!(
        conflict[0]["candidates"]["value"][0]["actionAreaId"]["value"],
        other
    );
    let orphan = bindings(vec![location(&id, &other)], vec![member(FILE, &valid)]);
    assert_eq!(orphan[0]["status"]["value"], "conflicting");
    let invalid = bindings(
        vec![marked(&id)],
        vec![member(FILE, &point(&id, &id, "bad"))],
    );
    assert_eq!(invalid[0]["status"]["value"], "invalid");
    let empty = bindings(vec![marked("bad")], vec![]);
    assert_eq!(empty[0]["status"]["value"], "invalid");
    assert_eq!(empty[0]["candidates"]["state"], "invalid");
}

#[test]
fn an_unreadable_neighbour_preserves_candidates_but_prevents_a_unique_match() {
    let id = text_of(1);
    let rows = bindings(
        vec![marked(&id), marked(&text_of(2))],
        vec![
            member(FILE, &point(&id, &id, &text_of(3))),
            TestEntry::stored(
                "metadata/8/entitycomponentnavpointmetadata.xml",
                b"<invalid",
            ),
        ],
    );
    assert_eq!(rows[0]["inventoryComplete"], false);
    assert_eq!(rows[0]["status"]["value"], "incomplete");
    assert_eq!(
        rows[0]["candidates"]["value"]
            .as_array()
            .expect("candidates")
            .len(),
        1
    );
    assert_eq!(rows[1]["status"]["value"], "incomplete");
    assert_eq!(rows[1]["candidates"]["value"], json!([]));
}
