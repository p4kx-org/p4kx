// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::{LocationVocabularyFamily, LocationVocabularyRows};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ValuesOnly,
};
use crate::catalog_read::original::OriginalValueFact;

type TestResult = Result<(), Box<dyn Error>>;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;
const SLOTS: LocationVocabularyFamily = LocationVocabularyFamily::ResourceSlots;

#[test]
fn location_values_observe_only_unreadable_inputs() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("locations.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let before = OriginalValueFact::observation_count();
    check_readable_slots(&values)?;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "readable fields and references do not require attribution"
    );
    values.with_location_inventories(ALL, None, |result| -> TestResult {
        let [row] = result.rows.as_slice() else {
            return Err("one inventory".into());
        };
        let [place] = row
            .locations()
            .value()
            .ok_or("registered locations")?
            .as_slice()
        else {
            return Err("one registration".into());
        };
        let place = place.value().ok_or("location")?;
        assert_eq!(place.lawful().value(), Some(&false), "readable flag");
        assert_eq!(
            place.visible_to_player().state(),
            SourceValueState::Unreadable,
            "invalid byte"
        );
        Ok(())
    })??;
    let after = OriginalValueFact::observation_count();
    assert_eq!(
        after - before,
        1,
        "only the failed flag requires an attempted read"
    );
    parsed.with_location_inventories(ALL, None, |result| {
        assert_eq!(
            result.coverage().incomplete_fields,
            [2],
            "checked field diagnosis"
        );
    })?;
    assert!(
        OriginalValueFact::observation_count() > after,
        "checked inventory observations"
    );
    Ok(())
}

fn check_readable_slots(values: &ValuesOnly<'_, '_>) -> TestResult {
    values.with_location_entity_declarations(ALL, None, None, |result| -> TestResult {
        let [row] = result.rows.as_slice() else {
            return Err("one entity declaration".into());
        };
        let slot = row.resource_slot().value().ok_or("resource slot")?;
        assert_eq!(slot.resolved_index(), Some(0), "physical target");
        Ok(())
    })??;
    values.with_location_vocabulary(SLOTS, ALL, None, |result| -> TestResult {
        let LocationVocabularyRows::ResourceSlots(rows) = result.rows else {
            return Err("resource slot family".into());
        };
        let [row] = rows.as_slice() else {
            return Err("one slot".into());
        };
        assert_eq!(
            row.number_of_resource_slots_per_entity().value(),
            Some(&-3),
            "authored count"
        );
        Ok(())
    })?
}

fn database() -> DataForgeBuilder {
    const SLOT: &str = "LocationResourceSlot";
    const COUNT: &str = "numberOfResourceSlotsPerEntity";
    const ENTITY: &str = "LocationEntityDeclaration";
    const INVENTORY: &str = "LandingZoneInventory";
    const PLACE: &str = "InventoryLocation";
    const SLOT_ID: u128 = 1;
    let place = TestInstance::new(PLACE)
        .value("lawful", TestValue::Bool(false))
        .value("visibleToPlayer", TestValue::Raw(vec![2]));
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(SLOT).field(COUNT, TestType::Int32))
        .structure(
            TestStruct::new(ENTITY).field("resourceSlot", TestType::ReferenceTo(SLOT.to_owned())),
        )
        .structure(
            TestStruct::new(PLACE)
                .field("lawful", TestType::Bool)
                .field("visibleToPlayer", TestType::Bool),
        )
        .structure(TestStruct::new(INVENTORY).array("locations", TestType::Class(PLACE.to_owned())))
        .record(
            TestRecord::new(SLOT_ID, SLOT, "FixtureSlot", "fixture/slot.xml")
                .value(COUNT, TestValue::Int32(-3)),
        )
        .record(
            TestRecord::new(2, ENTITY, "FixtureEntity", "fixture/entity.xml")
                .value("resourceSlot", TestValue::Reference(SLOT_ID)),
        )
        .record(
            TestRecord::new(3, INVENTORY, "FixtureInventory", "fixture/inventory.xml").value(
                "locations",
                TestValue::Array(vec![TestValue::Struct(place)]),
            ),
        )
}
