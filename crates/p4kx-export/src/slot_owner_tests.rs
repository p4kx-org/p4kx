// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::num::NonZeroUsize;

use p4kx_extraction::CancelToken;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestPort};

use super::{LoadoutOwnerKind, LoadoutOwnerSelection, Slot};
use crate::CatalogError;
use crate::build::original_input::ship_pool_test_input;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

#[path = "slot_issue_tests.rs"]
mod issues;
#[path = "slot_owner_parity_tests.rs"]
mod parity;

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn compact_queries_skip_catalog_stages_and_output() -> TestResult {
    use crate::catalog_queries::CatalogRecordSelection;
    use crate::catalog_queries::equipment::ItemDefinitionSelection;
    use crate::catalog_queries::sdk_scope::{self, Activity};

    let all = CatalogRecordSelection::All;
    ship_pool_test_input::with_input(&database(), Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let ((), events) = sdk_scope::observe(|| {
            parsed.with_manufacturer_names(all, None, |makers| assert!(makers.rows.is_empty()))?;
            parsed.with_ship_index(all, None, |ships| assert_eq!(ships.rows().len(), 2))?;
            let items =
                parsed.visit_part_index(ItemDefinitionSelection::Records(all), None, |_, _| {
                    Ok::<_, CatalogError>(())
                })?;
            assert_eq!(items.owner_count(), 2);
            let slots = parsed.visit_slot_owners_parallel(
                LoadoutOwnerSelection::RecordIndices(&[0]),
                NonZeroUsize::MIN,
                None,
                |owner| {
                    assert!(owner.slots.is_some());
                    Ok::<_, CatalogError>(())
                },
            )?;
            assert_eq!(slots.owner_count, 1);
            Ok(())
        })?;
        assert!(
            events
                .iter()
                .all(|activity| matches!(activity, Activity::ReadEntry(_))),
            "{events:?}"
        );
        Ok(())
    })
}

fn database() -> Vec<u8> {
    let owner = TestEntity::new(
        1,
        "Fixture_Root",
        "libs/foundry/records/entities/spaceships/root.xml",
    )
    .port(
        TestPort::new("mount")
            .sizes(0, 3)
            .flags("$visible uneditable $visible")
            .tags("$Offer Paint", "Required")
            .item_type("Container", ["Cargo", "Storage"])
            .item_type("Paints", Vec::<String>::new())
            .default_item(2),
    )
    .port(TestPort::new("spare"));
    let item = TestEntity::new(
        2,
        "Fixture_Container",
        "libs/foundry/records/entities/scitem/fixture/container.xml",
    )
    .port(TestPort::new("spare"));
    let empty = TestEntity::new(
        3,
        "Fixture_Empty",
        "libs/foundry/records/entities/spaceships/empty.xml",
    );
    let broken = TestEntity::new(
        4,
        "Fixture_Broken",
        "libs/foundry/records/entities/scitem/fixture/broken.xml",
    )
    .loadout(TestLoadout::Xml("synthetic/broken.xml".to_owned()));
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(owner.record())
        .record(item.record())
        .record(empty.record())
        .record(broken.record())
        .build()
}

fn check_fit(slot: &Slot<'_>) -> TestResult {
    assert_eq!(slot.min_size, Some(0), "zero is a declared size");
    assert_eq!(slot.max_size, Some(3), "maximum size");
    assert_eq!(
        slot.flags,
        ["visible", "uneditable", "visible"],
        "flag order and repetition"
    );
    assert_eq!(slot.port_tags, ["$Offer", "Paint"], "offered tag words");
    assert_eq!(slot.required_tags, ["Required"], "required tag words");
    let mut types = slot.types();
    let first = types.next().ok_or("first accepted type")?;
    assert_eq!(first.item_type, Some("Container"), "first type");
    assert_eq!(
        first.sub_types,
        ["Cargo", "Storage"],
        "declared subtype order"
    );
    let second = types.next().ok_or("second accepted type")?;
    assert_eq!(second.item_type, Some("Paints"), "second type");
    assert!(second.sub_types.is_empty(), "unrestricted subtypes");
    assert_eq!(types.len(), 0, "exactly two accepted types");
    Ok(())
}

#[test]
fn parent_indices_preserve_nested_and_root_occurrences_with_equal_names() -> TestResult {
    ship_pool_test_input::with_input(&database(), Vec::new(), |archive, _, forge, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let ship = forge.record(0).ok_or("root")?.guid();
        let item = forge.record(1).ok_or("item")?.guid();
        let summary = parsed.visit_slot_owners_parallel(
            LoadoutOwnerSelection::RecordIndices(&[0, 0, u32::MAX]),
            NonZeroUsize::MIN,
            None,
            |owner| -> TestResult {
                assert_eq!(owner.record_index, 0, "physical index");
                assert_eq!(owner.entity_guid, ship, "root GUID");
                assert_eq!(owner.entity_kind, LoadoutOwnerKind::Ship, "root category");
                let Some([mount, nested, spare]) = owner.slots else {
                    return Err("expected two root slots and one nested slot".into());
                };
                assert_eq!(mount.name, Some("mount"), "declared name");
                assert_eq!(mount.parent, None, "root slot");
                assert_eq!(mount.item_guid, Some(item), "factory item");
                assert_eq!(mount.item_class_name, Some("Fixture_Container"), "class");
                assert!(!mount.docked_vehicle, "attachment is an Item");
                assert_eq!(nested.name, spare.name, "independent repeated names");
                assert_eq!(nested.parent, Some(0), "under the first root");
                assert_eq!(spare.parent, None, "second root");
                assert_eq!(spare.item_guid, None, "unoccupied");
                check_fit(mount)
            },
        )?;
        assert_eq!(summary.owner_count, 1, "deduplicated physical selection");
        assert_eq!(
            summary.missing_record_indices,
            [u32::MAX],
            "missing selection"
        );
        Ok(())
    })
}

fn nested_database(width: usize) -> Vec<u8> {
    let owner = TestEntity::new(
        1,
        "Fixture_Root",
        "libs/foundry/records/entities/spaceships/root.xml",
    )
    .port(TestPort::new("root").default_item(2));
    let branch = TestEntity::new(
        2,
        "Fixture_Branch",
        "libs/foundry/records/entities/scitem/fixture/branch.xml",
    )
    .port(TestPort::new("branch").default_item(3))
    .port(TestPort::new("sibling"));
    let mut group = TestEntity::new(
        3,
        "Fixture_Group",
        "libs/foundry/records/entities/scitem/fixture/group.xml",
    );
    for index in 0..width {
        group = group.port(TestPort::new(format!("leaf{index}")));
    }
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(owner.record())
        .record(branch.record())
        .record(group.record())
        .build()
}

#[test]
fn wide_nested_slots_keep_parent_order_and_stop_at_a_visitor_error() -> TestResult {
    const WIDTH: usize = 64;
    let bytes = nested_database(WIDTH);
    ship_pool_test_input::with_input(&bytes, Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let mut visited = Vec::new();
        let result = session.parsed(None)?.visit_slot_owners_parallel(
            LoadoutOwnerSelection::RecordIndices(&[2, 0, 1, 0]),
            NonZeroUsize::new(3).ok_or("window")?,
            None,
            |owner| -> TestResult {
                visited.push(owner.record_index);
                let Some([root, branch, leaves @ .., sibling]) = owner.slots else {
                    return Err("missing nested slots".into());
                };
                assert_eq!(root.parent, None, "root position");
                assert_eq!(branch.parent, Some(0), "branch position");
                assert_eq!(leaves.len(), WIDTH, "all leaf ports");
                for (index, leaf) in leaves.iter().enumerate() {
                    assert_eq!(leaf.parent, Some(1), "leaf parent");
                    assert_eq!(
                        leaf.name,
                        Some(format!("leaf{index}").as_str()),
                        "leaf order"
                    );
                }
                assert_eq!(sibling.parent, Some(0), "sibling after the nested group");
                Err("visitor stopped".into())
            },
        );
        assert_eq!(visited, [0], "no callback after the visitor error");
        assert_eq!(
            result.expect_err("visitor error").to_string(),
            "visitor stopped",
            "the caller receives the original error"
        );
        Ok(())
    })
}

#[test]
fn empty_and_unresolved_owners_remain_distinct() -> TestResult {
    let broken = TestEntry::stored("Data/synthetic/broken.xml", "<broken>");
    ship_pool_test_input::with_input(&database(), vec![broken], |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let mut observed = Vec::new();
        let summary = session.parsed(None)?.visit_slot_owners_parallel(
            LoadoutOwnerSelection::RecordIndices(&[3, 2]),
            NonZeroUsize::new(2).ok_or("window")?,
            None,
            |owner| -> TestResult {
                observed.push((
                    owner.record_index,
                    owner.slots.map(<[_]>::len),
                    owner.dependencies_complete,
                ));
                Ok(())
            },
        )?;
        assert_eq!(
            observed,
            [(2, Some(0), true), (3, None, false)],
            "ordered row state and coverage"
        );
        assert_eq!(summary.row_count, 1, "only the resolved Ship emits a row");
        assert_eq!(
            summary.owners_with_incomplete_dependencies, 1,
            "rowless Item counts"
        );
        Ok(())
    })
}

#[test]
fn values_only_preserves_early_exit_and_does_not_change_checked_calls() -> TestResult {
    ship_pool_test_input::with_input(&database(), Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let window = NonZeroUsize::new(2).ok_or("window")?;
        let selection = LoadoutOwnerSelection::Ships;
        let values = parsed.values_only();
        let token = CancelToken::new();
        let mut visits = 0;
        let cancelled = values.visit_slot_owners_parallel::<CatalogError>(
            selection,
            window,
            Some(&token),
            |_| {
                visits += 1;
                token.cancel();
                Ok(())
            },
        );
        assert!(
            matches!(cancelled, Err(CatalogError::Cancelled)),
            "cancellation is preserved"
        );
        assert_eq!(visits, 1, "no later owner after cancellation");
        let mut attempted = Vec::new();
        let stopped = values.visit_slot_owners_parallel(
            selection,
            NonZeroUsize::MIN,
            None,
            |owner| -> TestResult {
                attempted.push(owner.record_index);
                Err("stop at first owner".into())
            },
        );
        assert_eq!(attempted, [0], "no later owner after a visitor error");
        assert_eq!(
            stopped.expect_err("visitor error").to_string(),
            "stop at first owner",
            "the original visitor error"
        );
        let checked =
            parsed
                .visit_slot_owners_parallel::<CatalogError>(selection, window, None, |_| Ok(()))?;
        assert_eq!(checked.owner_count, 2, "subsequent checked visit");
        assert!(
            checked.dependencies_complete,
            "checked coverage remains available"
        );
        Ok(())
    })
}

#[test]
fn cancellation_stops_delivery_after_the_current_owner() -> TestResult {
    ship_pool_test_input::with_input(&database(), Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let token = CancelToken::new();
        let mut visits = 0;
        let result = session
            .parsed(None)?
            .visit_slot_owners_parallel::<CatalogError>(
                LoadoutOwnerSelection::Ships,
                NonZeroUsize::new(2).ok_or("window")?,
                Some(&token),
                |_| {
                    visits += 1;
                    token.cancel();
                    Ok(())
                },
            );
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "original cancellation"
        );
        assert_eq!(visits, 1, "no callback after cancellation");
        Ok(())
    })
}
