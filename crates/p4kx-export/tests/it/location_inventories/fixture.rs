// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Borrow;

use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::starmap::{LocationInventory, with_location_inventories};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use crate::commodity_v3_fixture::{DcbOrigin, TestResult, open};

pub(super) const OWNER: u128 = 0xffff_0000;
pub(super) const CONTAINER: u128 = 0xffff_0001;
pub(super) const FAMILY: &str = "LandingZoneInventory";
const LOCATION: &str = "InventoryLocation";
const REDIRECT: &str = "LandingZoneInventoryRedirect";
const OBJECT: &str = "StarMapObject";
const STORAGE: &str = "InventoryContainer";

pub(crate) fn database(locations: &[u32], redirects: &[(u32, u32)]) -> DataForgeBuilder {
    let slots = locations.iter().enumerate().map(|(index, &id)| {
        TestValue::Struct(
            TestInstance::new(LOCATION)
                .value("location", TestValue::Reference(id.into()))
                .value("visibleToPlayer", TestValue::Bool(index == 0))
                .value("lawful", TestValue::Bool(index != 0))
                .value("impoundLocation", TestValue::Bool(index == 1)),
        )
    });
    let links = redirects.iter().map(|&(source, target)| {
        TestValue::Struct(
            TestInstance::new(REDIRECT)
                .value("location", TestValue::Reference(source.into()))
                .value("inventoryLocation", TestValue::Reference(target.into())),
        )
    });
    let mut database = schema()
        .record(
            owner(OWNER)
                .value("containerParams", TestValue::Reference(CONTAINER))
                .value("locations", TestValue::Array(slots.collect()))
                .value("locationRedirects", TestValue::Array(links.collect())),
        )
        .record(TestRecord::new(
            CONTAINER,
            STORAGE,
            "InventoryContainer.Store",
            "store.xml",
        ));
    // Physical Record order is independent of registration slot order.
    let mut records = locations.to_vec();
    records.sort_unstable();
    records.dedup();
    for id in records {
        database = database.record(TestRecord::new(
            id.into(),
            OBJECT,
            format!("StarMapObject.Place{id}"),
            format!("place{id}.xml"),
        ));
    }
    database
}

pub(super) fn owner(guid: u128) -> TestRecord {
    TestRecord::new(guid, FAMILY, "LandingZoneInventory.Local", "local.xml")
}

pub(crate) fn with_owner<T>(
    database: impl Borrow<DataForgeBuilder>,
    inspect: impl FnOnce(&LocationInventory<'_>) -> T,
) -> TestResult<T> {
    let (_folder, archive) = open(database.borrow(), DcbOrigin::Plain)?;
    with_location_inventories(&archive, CatalogRecordSelection::All, None, |snapshot| {
        let [owner] = snapshot.rows() else {
            return Err("expected one inventory owner".into());
        };
        Ok(inspect(owner))
    })?
}

fn schema() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .structure(TestStruct::new(OBJECT))
        .structure(TestStruct::new(STORAGE))
        .structure(
            TestStruct::new(LOCATION)
                .field("location", TestType::ReferenceTo(OBJECT.into()))
                .field("visibleToPlayer", TestType::Bool)
                .field("lawful", TestType::Bool)
                .field("impoundLocation", TestType::Bool),
        )
        .structure(
            TestStruct::new(REDIRECT)
                .field("location", TestType::ReferenceTo(OBJECT.into()))
                .field("inventoryLocation", TestType::ReferenceTo(OBJECT.into())),
        )
        .structure(
            TestStruct::new(FAMILY)
                .field("containerParams", TestType::ReferenceTo(STORAGE.into()))
                .array("locations", TestType::Class(LOCATION.into()))
                .array("locationRedirects", TestType::Class(REDIRECT.into())),
        )
}
