// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;

use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry, TestPort,
};

use super::{
    CatalogLanguageSelection, CatalogQuerySession, LoadoutOwnerSelection, TestResult,
    ship_pool_test_input,
};
use crate::catalog_queries::equipment::SlotReadIssues;

fn observed(
    database: &[u8],
    files: Vec<TestEntry>,
    indices: &[u32],
    expected_owners: usize,
    mut check: impl FnMut(u32, SlotReadIssues, Option<usize>) -> TestResult,
) -> TestResult {
    ship_pool_test_input::with_input(database, files, |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        for width in [1, 4] {
            let mut count = 0;
            let summary = parsed.values_only().visit_slot_owners_parallel(
                LoadoutOwnerSelection::RecordIndices(indices),
                NonZeroUsize::new(width).ok_or("window")?,
                None,
                |owner| -> TestResult {
                    assert!(owner.resolution_error.is_none(), "readable root");
                    count += 1;
                    check(
                        owner.record_index,
                        owner.observed_issues.ok_or("reported counts")?,
                        owner.slots.map(<[_]>::len),
                    )
                },
            )?;
            assert_eq!(count, indices.len(), "physical owners delivered");
            assert!(
                summary.failed_roots.is_empty(),
                "root failures remain separate"
            );
            assert_eq!(
                summary.owners_with_issues, expected_owners,
                "one count per affected owner"
            );
        }
        Ok(())
    })
}

#[test]
fn empty_ports_and_no_row_owners_have_independent_issue_counts() -> TestResult {
    const BROKEN_ITEM: u32 = 3;
    let broken = TestEntry::stored("Data/synthetic/broken.xml", "<broken>");
    observed(
        &super::database(),
        vec![broken],
        &[0, 1, 2, BROKEN_ITEM],
        1,
        |index, issues, slots| {
            if index == BROKEN_ITEM {
                assert!(slots.is_none(), "no item row");
                assert!(issues.loadout_issues > 0, "unreadable XML");
            } else {
                assert!(!issues.any(), "empty ports are valid");
                assert!(slots.is_some(), "all other rows present");
            }
            Ok(())
        },
    )
}

fn schema() -> DataForgeBuilder {
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
}

fn entity(guid: u128, name: &str) -> TestEntity {
    TestEntity::new(
        guid,
        name,
        format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
    )
}

#[test]
fn unresolved_targets_and_nested_xml_errors_count_once_per_owner() -> TestResult {
    let root = entity(1, "Root")
        .port(TestPort::new("child").default_item(2))
        .port(TestPort::new("xml").default_item(3));
    let child = entity(2, "Child").loadout(TestLoadout::Manual(vec![
        TestLoadoutEntry::reference("orphan", 999),
        TestLoadoutEntry::class("unknown", "FixtureMissing"),
    ]));
    let missing =
        entity(3, "MissingXml").loadout(TestLoadout::Xml("synthetic/missing.xml".to_owned()));
    let bytes = schema()
        .record(root.record())
        .record(child.record())
        .record(missing.record())
        .build();
    observed(&bytes, Vec::new(), &[0], 1, |_, issues, _| {
        assert_eq!(issues.unresolved_attachments, 2, "nested targets");
        assert!(issues.loadout_issues > 0, "child XML failure");
        Ok(())
    })
}

#[test]
fn docked_vehicle_is_a_deliberate_boundary() -> TestResult {
    let root = entity(1, "Parent").port(TestPort::new("dock").default_item(2));
    let child = entity(2, "Docked")
        .attach_type("NOITEM_Vehicle")
        .port(TestPort::new("orphan").default_item(999));
    let bytes = schema()
        .record(root.record())
        .record(child.record())
        .build();
    observed(&bytes, Vec::new(), &[0], 0, |_, issues, slots| {
        assert_eq!(slots, Some(1), "docked child stays collapsed");
        assert!(!issues.any(), "intentional boundary");
        Ok(())
    })
}

#[test]
fn missing_vehicle_patch_counts_as_a_vehicle_issue() -> TestResult {
    const PATH: &str = "Scripts/Entities/Vehicles/Implementations/Xml/IssueShip.xml";
    let vehicle = TestEntity::new(
        1,
        "Fixture_Vehicle",
        "libs/foundry/records/entities/spaceships/issue.xml",
    )
    .vehicle(PATH, "Observed");
    let bytes = schema().record(vehicle.record()).build();
    let xml = r#"<Vehicle><Parts><Part mass="2"/></Parts><Modifications>
        <Modification name="Observed" patchFile="Modifications/missing.xml"/>
    </Modifications></Vehicle>"#;
    let file = TestEntry::stored(format!("Data/{PATH}"), xml);
    observed(&bytes, vec![file], &[0], 1, |_, issues, _| {
        assert!(issues.vehicle_issues > 0, "missing implementation patch");
        assert_eq!(issues.loadout_issues, issues.vehicle_issues, "shared issue");
        assert_eq!(issues.unresolved_attachments, 0, "no unresolved port");
        Ok(())
    })
}

#[test]
fn ambiguous_docked_vehicle_keeps_the_selection_issue() -> TestResult {
    let root = entity(1, "Parent").loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
        "dock", "Docked",
    )]));
    let dock = |id, path: &str| {
        TestEntity::new(id, "Docked", path)
            .attach_type("NOITEM_Vehicle")
            .port(TestPort::new("unused").default_item(999))
    };
    let bytes = schema()
        .record(root.record())
        .record(dock(2, "entities/one.xml").record())
        .record(dock(3, "entities/two.xml").record())
        .build();
    observed(&bytes, Vec::new(), &[0], 1, |_, issues, slots| {
        assert_eq!(slots, Some(1), "docked child stays collapsed");
        assert_eq!(issues.loadout_issues, 1, "ambiguous class");
        assert_eq!(issues.unresolved_attachments, 0, "no child traversal");
        Ok(())
    })
}

#[test]
fn unreadable_nested_attachment_is_distinct_from_an_empty_port() -> TestResult {
    const PATH: &str = "entities/unreadable_target.xml";
    let nested = TestLoadout::Manual(vec![
        TestLoadoutEntry::empty("empty"),
        TestLoadoutEntry::reference("broken", 2),
    ]);
    let root = entity(1, "Root").loadout(TestLoadout::Manual(vec![
        TestLoadoutEntry::empty("parent").loadout(nested),
    ]));
    let mut bytes = schema()
        .record(root.record())
        .record(TestEntity::new(2, "Target", PATH).record())
        .build();
    let offset = bytes
        .windows(PATH.len())
        .position(|value| value == PATH.as_bytes())
        .ok_or("target path")?;
    *bytes.get_mut(offset).ok_or("first path byte")? = 0xff;
    observed(&bytes, Vec::new(), &[0], 1, |_, issues, slots| {
        assert_eq!(slots, Some(3), "parent, empty and unreadable");
        assert_eq!(issues.unresolved_attachments, 1, "unreadable target");
        Ok(())
    })
}
