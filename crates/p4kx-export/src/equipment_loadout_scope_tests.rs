// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;
use std::ops::ControlFlow;

use p4kx_assembly::LoadoutRecordCache;
use p4kx_extraction::{CancelToken, DataForge, RecordTree};
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestInstance, TestPort, TestRecord, TestStruct, TestType,
    TestValue,
};

use rayon::ThreadPoolBuilder;

use super::{FLAGS_ONLY, LoadoutOwnerSelection};
use crate::catalog_queries::CatalogRecordSelection;
use crate::entity_selection::{self, Selected};
use crate::loadout;
use crate::loadout::PortAdmission;
use crate::{CatalogError, Kind};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const ENTITY: &str = p4kx_assembly::ENTITY_TYPE;
const CONTAINER: &str = "SItemPortContainerComponentParams";

#[test]
fn malformed_loadout_selection_shapes_report_incomplete_without_decoder_errors() -> TestResult {
    let components = DataForgeBuilder::new()
        .structure(TestStruct::new(ENTITY).field("Components", TestType::Bool))
        .record(owner().value("Components", TestValue::Bool(true)));
    let ports = DataForgeBuilder::new()
        .structure(
            TestStruct::new(ENTITY)
                .array("Components", TestType::StrongPointer(CONTAINER.to_owned())),
        )
        .structure(TestStruct::new(CONTAINER).field("Ports", TestType::Bool))
        .record(owner().value(
            "Components",
            TestValue::Array(vec![TestValue::Struct(
                TestInstance::new(CONTAINER).value("Ports", TestValue::Bool(true)),
            )]),
        ));
    for database in [components, ports] {
        assert_scope(&database.build(), 0, &[0])?;
    }
    Ok(())
}

#[test]
fn unrelated_original_decoder_error_preserves_proved_loadout_absence() -> TestResult {
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new(ENTITY).field("FixtureUnrelated", TestType::Bool))
        .record(owner().value("FixtureUnrelated", TestValue::Raw(vec![2])))
        .build();
    assert_scope(&bytes, 1, &[])
}

#[test]
fn ship_roots_skip_standalone_item_admission_fields() -> TestResult {
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new(ENTITY).field("Components", TestType::Bool))
        .record(owner().value("Components", TestValue::Bool(true)))
        .record(TestRecord::new(
            2,
            ENTITY,
            "EntityClassDefinition.LoadoutShip",
            "libs/foundry/records/entities/spaceships/loadout_ship.xml",
        ))
        .build();
    let forge = DataForge::open(&bytes)?;
    let all = super::read(&forge, CatalogRecordSelection::All, None)?;
    assert_eq!(
        all.coverage.incomplete_fields,
        [0],
        "the standalone Item has malformed admission fields"
    );
    let ships = super::read_visit(&forge, LoadoutOwnerSelection::Ships, None)?;
    let [ship] = ships.owners.wanted.as_slice() else {
        return Err("one admitted Ship".into());
    };
    assert_eq!(ship.record_index, 1, "the Ship remains an admitted root");
    assert!(
        ships.owners.coverage.incomplete_fields.is_empty(),
        "Item admission is outside this selection"
    );
    assert!(
        ships.missing_record_indices.is_empty(),
        "only explicit batches report absent indices"
    );
    Ok(())
}

fn aliased_port_items() -> Vec<u8> {
    let item_path = "libs/foundry/records/entities/scitem/fixture";
    p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(
            TestEntity::new(1, "FirstItem", format!("{item_path}/first.xml"))
                .port(TestPort::new("port"))
                .record(),
        )
        .record(TestEntity::new(2, "NoPort", format!("{item_path}/empty.xml")).record())
        .record(
            TestEntity::new(1, "ItemAlias", format!("{item_path}/alias.xml"))
                .port(TestPort::new("alias_port"))
                .record(),
        )
        .build()
}

#[test]
fn all_and_batch_offer_only_admitted_physical_item_trees() -> TestResult {
    let bytes = aliased_port_items();
    let forge = DataForge::open(&bytes)?;
    let batch = [2, u32::MAX, 1, 0, 2];
    for (selection, missing) in [
        (
            LoadoutOwnerSelection::Records(CatalogRecordSelection::All),
            &[][..],
        ),
        (
            LoadoutOwnerSelection::RecordIndices(&batch),
            &[u32::MAX][..],
        ),
    ] {
        let baseline = super::read_visit(&forge, selection, None)?;
        let mut seeds = Vec::new();
        let pool = ThreadPoolBuilder::new().num_threads(2).build()?;
        let seeded = pool.install(|| {
            super::read_windowed(
                &forge,
                selection,
                None,
                NonZeroUsize::MAX,
                Some(|tree: RecordTree<'_>| {
                    seeds.push(tree.record_index());
                    ControlFlow::Continue(())
                }),
            )
        })?;
        assert_eq!(seeds, [0, 2], "the two physical Item aliases have ports");
        assert_eq!(
            seeded
                .owners
                .wanted
                .iter()
                .map(|wanted| wanted.record_index)
                .collect::<Vec<_>>(),
            baseline
                .owners
                .wanted
                .iter()
                .map(|wanted| wanted.record_index)
                .collect::<Vec<_>>(),
            "seeding changes no physical admission or tie order"
        );
        assert_eq!(
            seeded.owners.coverage, baseline.owners.coverage,
            "coverage is exact"
        );
        assert_eq!(
            seeded.missing_record_indices, missing,
            "batch missing indices are retained"
        );
    }
    Ok(())
}

#[test]
fn parallel_admission_reports_malformed_components_in_source_order() -> TestResult {
    let mut database = DataForgeBuilder::new()
        .structure(TestStruct::new(ENTITY).field("Components", TestType::Bool));
    for id in 1..=5 {
        let item = TestRecord::new(
            id,
            ENTITY,
            format!("EntityClassDefinition.Item{id}"),
            format!("libs/foundry/records/entities/scitem/fixture/item{id}.xml"),
        );
        database = database.record(item.value("Components", TestValue::Bool(true)));
    }
    let bytes = database.build();
    let forge = DataForge::open(&bytes)?;
    let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
    let baseline = super::read_visit(&forge, selection, None)?;
    let pool = ThreadPoolBuilder::new().num_threads(2).build()?;
    let actual = pool
        .install(|| super::read_windowed(&forge, selection, None, NonZeroUsize::MAX, FLAGS_ONLY))?;
    assert_eq!(actual.owners.coverage.incomplete_fields, [0, 1, 2, 3, 4]);
    assert_eq!(actual.owners.coverage, baseline.owners.coverage);
    assert!(
        actual.owners.wanted.is_empty(),
        "malformed components admit no Item"
    );
    Ok(())
}

fn port_items(count: u128) -> Vec<u8> {
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new());
    for id in 1..=count {
        let path = format!("libs/foundry/records/entities/scitem/fixture/item{id}.xml");
        database = database.record(
            TestEntity::new(id, format!("Item{id}"), path)
                .port(TestPort::new("port"))
                .record(),
        );
    }
    database.build()
}

#[test]
fn duplicate_seed_allows_later_items_until_the_cache_limit() -> TestResult {
    let bytes = port_items(5);
    let forge = DataForge::open(&bytes)?;
    let first = forge.record(0).ok_or("first Item")?;
    let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
    let two = NonZeroUsize::new(2).ok_or("two cache entries")?;
    let mut cache = LoadoutRecordCache::new(&forge, two, usize::MAX);
    assert!(
        cache.try_seed(first.tree()?),
        "the first Item is already in the cache"
    );
    let pool = ThreadPoolBuilder::new().num_threads(2).build()?;
    let admission = pool
        .install(|| super::admit(&forge, selection, None, NonZeroUsize::MAX, Some(&mut cache)))?;
    assert!(
        admission.has_seeds,
        "the duplicate leaves room for the second Item"
    );
    assert!(
        !cache.has_seed_capacity(),
        "the second Item fills the cache"
    );
    let indices: Vec<_> = admission
        .selected
        .owners
        .wanted
        .iter()
        .map(|item| item.record_index)
        .collect();
    assert_eq!(
        indices,
        [0, 1, 2, 3, 4],
        "cache admission cannot remove owners"
    );
    Ok(())
}

#[test]
fn cancellation_during_the_first_seed_stops_the_same_window() -> TestResult {
    let bytes = port_items(2);
    let forge = DataForge::open(&bytes)?;
    let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
    let pool = ThreadPoolBuilder::new().num_threads(2).build()?;
    let mut seeds = Vec::new();
    let cancel = CancelToken::new();
    let result = pool.install(|| {
        super::read_windowed(
            &forge,
            selection,
            Some(&cancel),
            NonZeroUsize::MAX,
            Some(|tree: RecordTree<'_>| {
                seeds.push(tree.record_index());
                cancel.cancel();
                ControlFlow::Continue(())
            }),
        )
    });
    assert!(matches!(result, Err(CatalogError::Cancelled)));
    assert_eq!(seeds, [0]);
    Ok(())
}

fn assert_scope(bytes: &[u8], errors: usize, incomplete: &[u32]) -> TestResult {
    let forge = DataForge::open(bytes)?;
    let record = forge.record(0).ok_or("original physical fixture Item")?;
    assert_eq!(
        entity_selection::select(&record, None)?,
        Some(Selected::Entity(Kind::Items)),
        "the original header admits this Item",
    );
    let tree = record.tree()?;
    assert_eq!(tree.error_count(), errors, "original decoder control");
    assert!(
        !loadout::carries_ports(&tree),
        "producer still omits this Item"
    );
    let admission = PortAdmission::read(&tree);
    assert!(!admission.wanted, "the query keeps the producer membership");
    let scope = super::read(&forge, CatalogRecordSelection::RecordIndex(0), None)?;
    assert!(scope.wanted.is_empty());
    assert_eq!(
        scope.coverage.incomplete_fields, incomplete,
        "scope covers only original loadout selection inputs"
    );
    assert_eq!(
        scope.coverage.unreadable_bodies,
        [] as [u32; 0],
        "the body remains readable even when a selection field has the wrong shape",
    );
    Ok(())
}

fn owner() -> TestRecord {
    TestRecord::new(
        1,
        ENTITY,
        "EntityClassDefinition.LoadoutAdmission",
        "libs/foundry/records/entities/scitem/fixture/admission.xml",
    )
}
