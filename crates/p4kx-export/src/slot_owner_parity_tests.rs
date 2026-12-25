// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::iter::Enumerate;
use std::num::NonZeroUsize;
use std::slice::Iter;
use std::thread;

use p4kx_extraction::{CancelToken, EvidenceStatus};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestEntry, TestPort};

use rayon::ThreadPoolBuilder;

use super::super::{LoadoutPort, Slot, SlotOwner};
use super::{
    CatalogLanguageSelection, CatalogQuerySession, LoadoutOwnerSelection, TestResult,
    ship_pool_test_input,
};
use crate::CatalogError;
use crate::catalog_queries::equipment::{
    LoadoutOwnerSnapshot, LoadoutVisitSummary, SlotValueOwner,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::contract_loadout::Loadout;

const WIDTH: usize = 64;
const DEPTH: u32 = 8;

fn deep_database() -> Vec<u8> {
    let mut builder = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8));
    for level in 1..=DEPTH {
        let entity = TestEntity::new(
            u128::from(level),
            format!("Fixture_Layer{level}"),
            format!("libs/foundry/records/entities/scitem/fixture/layer{level}.xml"),
        );
        let port = TestPort::new(format!("level{level}"));
        let port = if level == DEPTH {
            port
        } else {
            port.default_item(u128::from(level + 1))
        };
        builder = builder.record(entity.port(port).record());
    }
    builder.build()
}

#[test]
fn successful_slot_visits_match_every_resolved_port_and_fit() -> TestResult {
    for workers in [1, 2] {
        let pool = ThreadPoolBuilder::new().num_threads(workers).build()?;
        pool.install(|| compare_fixtures().map_err(|error| error.to_string()))?;
    }
    Ok(())
}

fn compare_fixtures() -> TestResult {
    let broken = TestEntry::stored("Data/synthetic/broken.xml", "<broken>");
    compare(&super::database(), vec![broken], &[3, 0, 1, 0, 2, u32::MAX])?;
    compare(
        &super::nested_database(WIDTH),
        Vec::new(),
        &[2, 0, 1, 0, u32::MAX],
    )?;
    compare(&deep_database(), Vec::new(), &[DEPTH - 1, 0, 0, u32::MAX])?;
    compare(&super::database(), Vec::new(), &[u32::MAX])
}

#[test]
fn parallel_item_survey_stops_delivery_on_error_or_cancellation() -> TestResult {
    ship_pool_test_input::with_input(&deep_database(), Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let view = parsed.values_only();
        let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
        for size in [1, 2, usize::MAX] {
            let window = NonZeroUsize::new(size).ok_or("window")?;
            let mut visits = 0;
            let stopped = view.visit_slot_owners_with_parallel_survey(
                selection,
                window,
                None,
                |_| -> TestResult {
                    visits += 1;
                    Err("stop slot visit".into())
                },
            );
            assert_eq!(visits, 1, "visitor error stops delivery");
            assert_eq!(
                stopped.expect_err("visitor error").to_string(),
                "stop slot visit",
                "original visitor error"
            );
            let token = CancelToken::new();
            let mut received = 0;
            let cancelled = view.visit_slot_owners_with_parallel_survey::<CatalogError>(
                selection,
                window,
                Some(&token),
                |_| {
                    received += 1;
                    token.cancel();
                    Ok(())
                },
            );
            assert_eq!(received, 1, "cancellation stops delivery");
            assert!(
                matches!(cancelled, Err(CatalogError::Cancelled)),
                "original cancellation"
            );
        }
        Ok(())
    })
}

#[test]
fn vehicle_xml_supplies_slots_without_a_record_definition() -> TestResult {
    use p4kx_testkit::{TestLoadout, TestLoadoutEntry};

    const VEHICLE: &str = "Scripts/Entities/Vehicles/Implementations/Xml/Slots.xml";
    let vehicle = TestEntity::new(
        1,
        "Fixture_Vehicle",
        "libs/foundry/records/entities/spaceships/vehicle.xml",
    )
    .vehicle(VEHICLE, "")
    .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
        "mount", 2,
    )]));
    let item = TestEntity::new(
        2,
        "Fixture_Weapon",
        "libs/foundry/records/entities/scitem/fixture/weapon.xml",
    );
    let bytes = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(vehicle.record())
        .record(item.record())
        .build();
    let xml = r#"<Vehicle><Parts><Part name="mount" class="ItemPort">
            <ItemPort minSize="1" maxSize="3" flags="$uneditable swapOnly">
                <Types><Type type="WeaponGun" subtypes="Gun,Rocket"/></Types>
            </ItemPort>
        </Part></Parts></Vehicle>"#;
    let file = TestEntry::stored(format!("Data/{VEHICLE}"), xml);
    compare(&bytes, vec![file], &[0, u32::MAX])
}

fn compare(bytes: &[u8], files: Vec<TestEntry>, indices: &[u32]) -> TestResult {
    ship_pool_test_input::with_input(bytes, files, |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let canonical = session.parsed(None)?;
        let compact = session.parsed(None)?;
        let selection = LoadoutOwnerSelection::RecordIndices(indices);
        let window = NonZeroUsize::new(3).ok_or("window")?;
        let mut order = Vec::new();
        let original =
            canonical.visit_loadout_owners_parallel(selection, window, None, |owner| {
                order.push(owner.record_index);
                Ok::<_, CatalogError>(())
            })?;
        let mut expected = order.iter().copied();
        let summary = compact.visit_slot_owners_parallel(
            selection,
            window,
            None,
            |actual| -> TestResult {
                assert_eq!(expected.next(), Some(actual.record_index), "owner order");
                let single = [actual.record_index];
                let snapshot = canonical.visit_loadout_owners_parallel(
                    LoadoutOwnerSelection::RecordIndices(&single),
                    window,
                    None,
                    |owner| compare_owner(actual, owner),
                )?;
                assert_eq!(snapshot.owner_count, 1, "one physical source per callback");
                Ok(())
            },
        )?;
        assert_eq!(expected.next(), None, "every selected owner visited");
        compare_values(&compact, &canonical, selection, window, &order, &original)?;
        assert_eq!(summary.owner_count, original.owner_count, "distinct owners");
        assert_eq!(summary.row_count, original.row_count, "resolved rows");
        assert_eq!(
            summary.missing_record_indices,
            [u32::MAX],
            "missing physical source"
        );
        assert_eq!(
            summary.owners_with_incomplete_dependencies,
            original.owners_with_incomplete_dependencies,
            "incomplete dependencies"
        );
        Ok(())
    })
}

fn compare_values(
    compact: &ParsedCatalogQueries<'_>,
    canonical: &ParsedCatalogQueries<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    order: &[u32],
    original: &LoadoutVisitSummary,
) -> TestResult {
    let view = compact.values_only();
    let mut serial = Vec::new();
    let mut surveyed = Vec::new();
    let first =
        view.visit_slot_owners_parallel(selection, window, None, |owner| -> TestResult {
            compare_value_owner(canonical, owner)?;
            serial.push((owner.record_index, owner.observed_issues));
            Ok(())
        })?;
    let caller = thread::current().id();
    let second = view.visit_slot_owners_with_parallel_survey(
        selection,
        window,
        None,
        |owner| -> TestResult {
            assert_eq!(
                thread::current().id(),
                caller,
                "visitor stays on the caller"
            );
            compare_value_owner(canonical, owner)?;
            surveyed.push((owner.record_index, owner.observed_issues));
            Ok(())
        },
    )?;
    assert!(
        serial
            .iter()
            .map(|(index, _)| *index)
            .eq(order.iter().copied()),
        "values-only order"
    );
    assert_eq!(surveyed, serial, "same order and resolution issues");
    assert_eq!(second.selection, first.selection, "physical diagnostics");
    assert_eq!(
        second.failed_roots, first.failed_roots,
        "failed resolutions"
    );
    assert_eq!(
        second.owners_with_issues, first.owners_with_issues,
        "issue count"
    );
    for values in [first, second] {
        assert!(matches!(values.evidence, EvidenceStatus::Unassessed));
        assert_eq!(
            values.owner_count, original.owner_count,
            "values-only owners"
        );
        assert_eq!(values.row_count, original.row_count, "values-only rows");
        assert_eq!(
            values.missing_record_indices,
            [u32::MAX],
            "values-only misses"
        );
    }
    Ok(())
}

fn compare_value_owner(
    canonical: &ParsedCatalogQueries<'_>,
    actual: &SlotValueOwner<'_>,
) -> TestResult {
    assert!(actual.resolution_error.is_none(), "readable fixture owner");
    assert!(matches!(actual.evidence, EvidenceStatus::Unassessed));
    let one = [actual.record_index];
    let snapshot = canonical.visit_loadout_owners_parallel(
        LoadoutOwnerSelection::RecordIndices(&one),
        NonZeroUsize::MIN,
        None,
        |owner| {
            assert_eq!(actual.entity_guid, owner.entity_guid, "values-only GUID");
            assert_eq!(actual.entity_kind, owner.entity_kind, "values-only kind");
            compare_slots(actual.slots, owner)
        },
    )?;
    assert_eq!(snapshot.owner_count, 1, "one physical source");
    Ok(())
}

fn compare_owner(actual: &SlotOwner<'_>, owner: &LoadoutOwnerSnapshot) -> TestResult {
    assert_eq!(actual.entity_guid, owner.entity_guid, "owner GUID");
    assert_eq!(actual.entity_kind, owner.entity_kind, "owner kind");
    assert_eq!(
        actual.dependencies_complete,
        owner.dependencies.is_complete(),
        "owner coverage"
    );
    compare_slots(actual.slots, owner)
}

fn compare_slots(slots: Option<&[Slot<'_>]>, owner: &LoadoutOwnerSnapshot) -> TestResult {
    let ports = owner.row.as_ref().map(Loadout::ports);
    match (slots, ports) {
        (None, None) => Ok(()),
        (Some(slots), Some(ports)) => {
            let mut rows = slots.iter().enumerate();
            compare_ports(&mut rows, ports, None)?;
            assert!(rows.next().is_none(), "no extra compact slots");
            Ok(())
        }
        _ => Err("presence of the canonical row differs".into()),
    }
}

fn compare_ports(
    rows: &mut Enumerate<Iter<'_, Slot<'_>>>,
    ports: &[LoadoutPort],
    parent: Option<usize>,
) -> TestResult {
    for port in ports {
        let (index, slot) = rows.next().ok_or("missing compact slot")?;
        assert_eq!(slot.parent, parent, "parent position");
        assert_eq!(
            slot.name,
            port.name().value().map(String::as_str),
            "port name"
        );
        assert_eq!(slot.min_size, port.min_size(), "minimum size");
        assert_eq!(slot.max_size, port.max_size(), "maximum size");
        assert_eq!(slot.flags, port.flags(), "ordered flags");
        assert_eq!(slot.port_tags, port.port_tags(), "offered tags");
        assert_eq!(slot.required_tags, port.required_tags(), "required tags");
        assert_eq!(slot.item_guid, port.item_guid(), "attached GUID");
        assert_eq!(
            slot.item_class_name,
            port.item_class_name(),
            "attachment class"
        );
        assert_eq!(slot.docked_vehicle, port.docked_vehicle(), "docked vehicle");
        let mut types = slot.types();
        for kind in port.types() {
            let accepted = types.next().ok_or("missing accepted type")?;
            assert_eq!(
                accepted.item_type,
                kind.source_item_type().value().map(String::as_str),
                "accepted item type"
            );
            assert_eq!(accepted.sub_types, kind.sub_types(), "ordered subtypes");
        }
        assert_eq!(types.len(), 0, "no extra accepted types");
        compare_ports(rows, port.ports(), Some(index))?;
    }
    Ok(())
}

#[test]
fn resolved_slot_trees_compare_root_and_exact_capacity_growth() -> TestResult {
    measure(&super::nested_database(WIDTH), 0, WIDTH + 3, true)?;
    measure(&super::nested_database(WIDTH), 2, WIDTH, false)?;
    measure(&deep_database(), 0, usize::try_from(DEPTH)?, true)?;
    measure(&super::database(), 2, 0, false)
}

fn measure(bytes: &[u8], owner: u32, expected: usize, grows: bool) -> TestResult {
    use std::io::{self, Write as _};

    ship_pool_test_input::with_input(bytes, Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let summary = session.parsed(None)?.visit_loadout_owners_parallel(
            LoadoutOwnerSelection::RecordIndices(&[owner]),
            NonZeroUsize::MIN,
            None,
            |snapshot| -> TestResult {
                let ports = snapshot.row.as_ref().ok_or("resolved row")?.ports();
                let mut slots = Vec::with_capacity(Slot::count(ports, None)?);
                let initial = slots.capacity();
                Slot::append(&mut slots, ports, None, None)?;
                assert_eq!(slots.len(), expected, "complete slot projection");
                assert_eq!(
                    slots.capacity(),
                    initial,
                    "exact reservation needs no growth"
                );
                let mut replay = Vec::with_capacity(ports.len());
                let mut growths = 0;
                for slot in slots {
                    let before = replay.capacity();
                    replay.push(slot);
                    growths += usize::from(replay.capacity() != before);
                }
                assert_eq!(growths > 0, grows, "root reservation growth");
                writeln!(
                    io::stderr().lock(),
                    "BENCH roots={} slots={expected} root_growths={growths} exact_growths=0",
                    ports.len()
                )?;
                Ok(())
            },
        )?;
        assert_eq!(summary.owner_count, 1, "one measured owner");
        Ok(())
    })
}
