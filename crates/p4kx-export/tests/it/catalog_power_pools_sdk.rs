// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::equipment::resource_topology::{
    PowerPoolField, PowerPoolSlots, with_resource_network_links,
};
use p4kx_extraction::SourceValueState;
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

const ENTITY: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const PORTS: &str = "SItemPortContainerComponentParams";
const SETUP: &str = "ResourceNetworkPowerPoolSetup";
const BASE: &str = "FixturePool";
const DYNAMIC: &str = "DynamicPowerPool";
const FIXED: &str = "FixedPowerPool";
const ITEM: &str = "FixturePowerItem";

fn ports() -> TestInstance {
    let dynamic = |kind, count| {
        TestValue::Struct(
            TestInstance::new(DYNAMIC)
                .value("itemType", kind)
                .value("maxItemCount", TestValue::Int32(count)),
        )
    };
    let fixed = TestValue::Struct(
        TestInstance::new(FIXED)
            .value("itemType", TestValue::text("Pump"))
            .value("poolSize", TestValue::Int32(8)),
    );
    let slots = TestValue::Array(vec![
        dynamic(TestValue::text("Fan"), -1),
        TestValue::Null,
        fixed,
        dynamic(super::fixture::bad_string(), 0),
    ]);
    let setup = TestInstance::new(SETUP)
        .value("maxDefaultDistribution", TestValue::Bool(false))
        .value("itemPools", slots);
    TestInstance::new(PORTS).value("resourceNetworkPowerPools", TestValue::Struct(setup))
}

fn database() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .enumeration(ITEM, ["Fan", "Pump"])
        .structure(
            TestStruct::new(ENTITY)
                .array("Components", TestType::StrongPointer(COMPONENT.to_owned())),
        )
        .structure(TestStruct::new(COMPONENT))
        .structure(TestStruct::new(PORTS).parent(COMPONENT).field(
            "resourceNetworkPowerPools",
            TestType::Class(SETUP.to_owned()),
        ))
        .structure(
            TestStruct::new(SETUP)
                .field("maxDefaultDistribution", TestType::Bool)
                .array("itemPools", TestType::StrongPointer(BASE.to_owned())),
        )
        .structure(TestStruct::new(BASE).field("itemType", TestType::Enum(ITEM.to_owned())))
        .structure(
            TestStruct::new(DYNAMIC)
                .parent(BASE)
                .field("maxItemCount", TestType::Int32),
        )
        .structure(
            TestStruct::new(FIXED)
                .parent(BASE)
                .field("poolSize", TestType::Int32),
        )
        .record(
            TestRecord::new(
                0x500,
                ENTITY,
                "EntityClassDefinition.FixturePower",
                "libs/foundry/records/entities/spaceships/fixture_power.xml",
            )
            .value(
                "Components",
                TestValue::Array(vec![TestValue::Struct(ports())]),
            ),
        )
}

#[test]
fn power_pool_views_preserve_slots_counts_and_original_evidence() -> TestResult {
    let (_directory, archive) = common::open(&database(), DcbOrigin::Encrypted)?;
    with_resource_network_links(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("expected one link declaration".into());
            };
            let setup = row.power_pools().ok_or("missing setup")?;
            assert_eq!(
                setup.max_default_distribution().into_value(),
                Some(false),
                "false is a declared switch"
            );
            let slots = setup.item_pools().into_value().ok_or("missing slots")?;
            assert!(
                slots.slots().map(|(i, _)| i).eq(0..4),
                "each authored position survives"
            );
            let first = slots.get(0).into_value().ok_or("missing dynamic pool")?;
            assert_eq!(first.source_type().value(), Some(&DYNAMIC), "concrete type");
            assert_eq!(
                first.item_type().into_value(),
                Some("Fan"),
                "authored option"
            );
            let count = first.max_item_count();
            assert_eq!(count.into_value(), Some(-1), "signed count is preserved");
            let original = count.node().ok_or("count source")?;
            assert_eq!(
                original.value().origin().contains_encrypted_source(),
                Some(true),
                "original marker"
            );
            assert!(
                row.resource_network_power_pools()
                    .value()
                    .ok_or("arena")?
                    .values()
                    .iter()
                    .any(|node| std::ptr::eq(original, node)),
                "typed view borrows the retained occurrence"
            );
            assert!(
                matches!(first.pool_size(), PowerPoolField::Missing),
                "dynamic has no fixed size"
            );
            check_remaining_slots(slots)?;
            Ok(())
        },
    )?
}

fn check_remaining_slots(slots: PowerPoolSlots<'_, '_>) -> TestResult {
    let null = slots.get(1);
    assert!(
        matches!(null, PowerPoolField::Unavailable(_)),
        "null slot remains addressable"
    );
    assert_eq!(
        null.node().ok_or("null occurrence")?.value().state(),
        SourceValueState::Null,
        "explicit null"
    );
    let fixed = slots.get(2).into_value().ok_or("missing fixed pool")?;
    assert_eq!(fixed.pool_size().into_value(), Some(8), "fixed size");
    assert!(
        matches!(fixed.max_item_count(), PowerPoolField::Missing),
        "fixed size is independent of item count"
    );
    let last = slots.get(3).into_value().ok_or("missing last pool")?;
    assert_eq!(
        last.max_item_count().into_value(),
        Some(0),
        "zero remains known"
    );
    let bad = last.item_type().node().ok_or("unreadable option")?;
    assert_eq!(
        bad.value().state(),
        SourceValueState::Unreadable,
        "bad option has a source state"
    );
    assert!(bad.original_error().is_some(), "decoder detail is retained");
    assert!(
        matches!(slots.get(4), PowerPoolField::Missing),
        "out of bounds differs from null"
    );
    Ok(())
}
