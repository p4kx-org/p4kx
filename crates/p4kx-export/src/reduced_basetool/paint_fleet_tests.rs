// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, ProvenanceMode, SourceInventory, SourceLocation, SourceUseRole};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestLoadout,
    TestLoadoutEntry, TestPort, TestRecord, TestStruct, TestType, TestValue, entity_schema,
};
use serde_json::{Value, json};

use super::super::ReducedError;
use super::{SHIPS, collect_items};
use crate::catalog_queries::equipment::paints::{
    ObservedPaintFleet, PaintCompatibilitySnapshot, PaintCompatibilityStatus, PaintSelection,
};
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use crate::reduced_basetool::record_targets::RecordTargets;
use crate::{CatalogError, CatalogOptions, build_catalog};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[path = "paint_fleet_visitor_tests.rs"]
mod visitor;

const PAINT_RECORD: u32 = 0;
const ATLS_RECORD: u32 = 5;
const DRIVER_RECORD: u32 = 7;

const TAG_PATH: &str = "libs/foundry/records/tagdatabase/tagdatabase.tagdatabase.xml";
const ACTOR_PATH: &str = "libs/foundry/records/actor/actors/argo_atls";
const DRIVER_CLASS: &str = "argo_atls_powersuit_scitem_seat_driver";
const DRIVER_GUID: u128 = 8;
const MODE_GUID: u128 = 9;
const SEAT: &str = "SCItemSeatParams";
const SEAT_TYPE: &str = "SeatTypes";
const ATTACHMENT: &str = "SCSeatActorAttachmentParams";
const ATTACHMENT_TYPE: &str = "SCSeatActorAttachmentType";
const MODE: &str = "OperatorModeAvailabilityParams";
const CONTROLS: [&str; 4] = [
    "SActorComponentParams",
    "SSCItemControllableManagerParams",
    "ItemControlComponentParams",
    "ItemControllerComponentParams",
];

#[test]
fn catalog_reduced_and_sdk_paints_keep_exosuits_and_physical_ship_aliases() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = open_archive(scratch.path(), driver(), None)?;
    let catalog = build_catalog(&archive, &CatalogOptions::new(UNIX_EPOCH))?;
    let catalog: Value = serde_json::from_slice(catalog.json())?;
    let catalog = catalog.get("catalog").ok_or("normal catalog envelope")?;
    let owners = catalog["ships"]
        .as_array()
        .ok_or("normal catalog Ship rows")?;
    assert_eq!(owners.len(), 3);
    let exosuit = owners
        .iter()
        .find(|row| row["recordIndex"]["value"] == ATLS_RECORD)
        .ok_or("admitted Actor Paint owner")?;
    assert_eq!(exosuit["recordPath"]["value"], ACTOR_PATH);
    assert_eq!(exosuit["vehicleKind"]["value"], "exosuit");

    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let exact = parsed.read_paint_compatibility(PaintSelection::RecordIndex(PAINT_RECORD), None)?;
    assert_eq!(exact.status, PaintCompatibilityStatus::Found);
    let paint = serde_json::to_value(exact.row.ok_or("exact Paint compatibility row")?)?;
    assert!(
        paint["itemGuid"].is_string(),
        "Paint owner GUID stays scalar"
    );
    let origin = &paint["fieldOrigins"]["/itemGuid"];
    assert_eq!(
        origin,
        &json!({"containsEncryptedSource": false}),
        "MarkersOnly Paint origin retains the original header marker"
    );
    assert_eq!(exact.ship_record_indices, [1, 2, ATLS_RECORD]);
    assert_eq!(catalog["paints"], json!([paint]));

    let targets = parsed.with_reduced_ships(None, |snapshot| {
        let mut targets = RecordTargets::default();
        for row in snapshot.rows() {
            targets.insert(SHIPS, row.source())?;
        }
        Ok::<_, ReducedError>(targets)
    })??;
    let (_, reduced) = collect_items(
        &parsed,
        scratch.path(),
        None,
        &targets,
        super::DefaultMountIndex::reduced(),
    )?;
    assert_eq!(
        serde_json::to_value(reduced)?,
        json!([{
            "itemGuid": paint["itemGuid"],
            "shipGuids": paint["shipGuids"],
            "fieldOrigins": paint["fieldOrigins"],
            "itemRecordIndex": PAINT_RECORD,
            "shipRecordIndices": exact.ship_record_indices,
        }]),
    );
    Ok(())
}

#[test]
fn unreadable_exosuit_driver_leaves_paint_fleet_coverage_partial() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = open_archive(scratch.path(), driver().with_instance_index(u16::MAX), None)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let exact = parsed.read_paint_compatibility(PaintSelection::RecordIndex(PAINT_RECORD), None)?;

    assert_eq!(exact.status, PaintCompatibilityStatus::Partial);
    check_marker_inventory(&exact.source_inventory);
    let private = parsed.paint_source_witness(PaintSelection::RecordIndex(PAINT_RECORD))?;
    assert_eq!(
        exact.status, private.status,
        "both readers report the same incomplete ship fleet"
    );
    assert_eq!(
        exact.ship_record_indices, private.ship_record_indices,
        "both readers keep the same physical ships"
    );
    check_paint_owner_header(&private)?;
    let records = exact.ship_records.as_ref().ok_or("Ship coverage")?;
    assert_eq!(records.incomplete_fields, [ATLS_RECORD]);
    let inputs = exact
        .compatibility_inputs
        .as_ref()
        .ok_or("Paint fit evidence")?;
    assert!(!inputs.source_set_complete());
    assert!(
        inputs.source_uses_refs().is_empty(),
        "the public partial fit carries immediate markers"
    );
    let original = private
        .compatibility_inputs
        .as_ref()
        .ok_or("original partial compatibility input")?;
    assert_eq!(
        inputs.contains_encrypted_source(),
        original.contains_encrypted_source(),
        "both reads identify the same input encryption"
    );
    assert!(
        !original.source_set_complete(),
        "the original fit is incomplete"
    );
    check_failed_driver(&private)?;

    parsed.with_reduced_items(None, |archive, input, _| {
        let fleet = ObservedPaintFleet::read(archive, input, None)?;
        assert!(
            !fleet.complete,
            "the reduced fleet cannot certify every Ship"
        );
        Ok::<(), CatalogError>(())
    })?;
    Ok(())
}

fn check_marker_inventory(inventory: &SourceInventory) {
    assert_eq!(
        inventory.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "the public SDK evidence profile"
    );
    assert_eq!(inventory.source_count(), 0, "marker sources");
    assert_eq!(inventory.use_count(), 0, "marker uses");
}

fn check_failed_driver(exact: &PaintCompatibilitySnapshot) -> TestResult {
    let inputs = exact
        .compatibility_inputs
        .as_ref()
        .ok_or("original compatibility inputs")?;
    let attempt = exact
        .source_inventory
        .iter_uses()
        .find(|used| {
            used.role() == SourceUseRole::Attempted
                && matches!(
                    used.location(),
                    SourceLocation::Subresource { namespace, indices, field }
                        if namespace == "dataforgeRecordBody"
                            && indices.as_slice() == [u64::from(DRIVER_RECORD)]
                            && field == "body"
                )
        })
        .ok_or("the exact driver body read attempt must remain in the inventory")?;
    assert!(
        !inputs.source_uses_refs().contains(attempt.id()),
        "a failed driver read supplies no compatibility input"
    );
    Ok(())
}

fn check_paint_owner_header(snapshot: &PaintCompatibilitySnapshot) -> TestResult {
    let paint = snapshot.row.as_ref().ok_or("partial Paint row")?;
    let origin = paint.item_guid_origin();
    assert!(
        origin.source_set_complete(),
        "the physical Paint header was read"
    );
    assert_eq!(
        origin.source_uses_refs().len(),
        1,
        "one raw GUID supplies the value"
    );
    let original = snapshot
        .source_inventory
        .iter_uses()
        .find(|used| origin.source_uses_refs().contains(used.id()))
        .ok_or("the Paint GUID references its original header")?;
    assert_eq!(
        original.role(),
        SourceUseRole::Payload,
        "the raw GUID is payload"
    );
    assert!(
        matches!(original.location(), SourceLocation::Subresource { namespace, indices, field }
            if namespace == "dataforgeRecordHeader" && indices.as_slice() == [u64::from(PAINT_RECORD)] && field == "guid"),
        "the origin references only the selected physical Paint header"
    );
    Ok(())
}

fn open_archive(
    scratch: &Path,
    driver: TestRecord,
    extra_paint: Option<TestRecord>,
) -> TestResult<Archive> {
    let path = scratch.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            database(driver, extra_paint),
        ))
        .entry(TestEntry::stored(
            "Data/Libs/CosmoTools/LayerRecovery/LayerBackups.xml",
            b"<LayerBackups/>",
        ))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

fn database_schema() -> DataForgeBuilder {
    let mut source = entity_schema(DataForgeBuilder::new().version(8));
    for component in CONTROLS {
        source = source.structure(TestStruct::new(component).parent("DataForgeComponentParams"));
    }
    source
        .enumeration(SEAT_TYPE, ["HOTAS_C_L"])
        .enumeration(ATTACHMENT_TYPE, ["Host"])
        .structure(
            TestStruct::new(SEAT)
                .parent("DataForgeComponentParams")
                .field("seatType", TestType::Enum(SEAT_TYPE.to_owned()))
                .field("actorAttachment", TestType::Class(ATTACHMENT.to_owned()))
                .field(
                    "availableOperatorModes",
                    TestType::ReferenceTo(MODE.to_owned()),
                ),
        )
        .structure(
            TestStruct::new(ATTACHMENT).field("type", TestType::Enum(ATTACHMENT_TYPE.to_owned())),
        )
        .structure(TestStruct::new(MODE))
        .structure(
            TestStruct::new("Tag")
                .field("tagName", TestType::String)
                .array("children", TestType::ReferenceTo("Tag".to_owned())),
        )
        .structure(
            TestStruct::new("TagDatabase").array("tags", TestType::ReferenceTo("Tag".to_owned())),
        )
}

fn database(driver: TestRecord, extra_paint: Option<TestRecord>) -> Vec<u8> {
    let source = database_schema()
        .record(
            TestEntity::new(
                1,
                "fixture_paint",
                "libs/foundry/records/entities/scitem/ships/paints/fixture_paint.xml",
            )
            .attach_type("Paints")
            .tags("Fixture")
            .record(),
        )
        .record(ship("fixture_alpha"))
        .record(ship("fixture_beta"))
        .record(
            TestRecord::new(3, "TagDatabase", "TagDatabase.TagDatabase", TAG_PATH)
                .value("tags", TestValue::Array(vec![TestValue::Reference(4)])),
        )
        .record(
            TestRecord::new(4, "Tag", "Tag.Fixture", TAG_PATH)
                .value("tagName", TestValue::text("Fixture"))
                .value("children", TestValue::Array(Vec::new())),
        )
        .record(exosuit())
        .record(
            TestEntity::new(
                7,
                "ARGO_ATLS_GEO",
                "libs/foundry/records/actor/actors/argo_atls_geo",
            )
            .port(paint_port())
            .record(),
        )
        .record(driver)
        .record(TestRecord::new(
            MODE_GUID,
            MODE,
            "OperatorModeAvailability_Fixture",
            "libs/foundry/records/operatormodes/fixture",
        ));
    match extra_paint {
        Some(paint) => source.record(paint).build(),
        None => source.build(),
    }
}

fn ship(class: &str) -> TestRecord {
    TestEntity::new(
        2,
        class,
        format!("libs/foundry/records/entities/spaceships/{class}.xml"),
    )
    .port(paint_port())
    .record()
}

fn exosuit() -> TestRecord {
    let mut entity = TestEntity::new(6, "ARGO_ATLS", ACTOR_PATH)
        .attach_type("NOITEM_Vehicle")
        .sub_type("Vehicle_PowerSuit")
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
            "seat_driver",
            DRIVER_GUID,
        )]))
        .port(TestPort::new("seat_driver"))
        .port(paint_port());
    for component in CONTROLS {
        entity = entity.component(TestValue::Struct(TestInstance::new(component)));
    }
    entity.record()
}

fn driver() -> TestRecord {
    TestEntity::new(
        DRIVER_GUID,
        DRIVER_CLASS,
        format!("libs/foundry/records/entities/scitem/vehicles/seat/{DRIVER_CLASS}"),
    )
    .component(TestValue::Struct(
        TestInstance::new(SEAT)
            .value("seatType", TestValue::text("HOTAS_C_L"))
            .value(
                "actorAttachment",
                TestValue::Struct(
                    TestInstance::new(ATTACHMENT).value("type", TestValue::text("Host")),
                ),
            )
            .value("availableOperatorModes", TestValue::Reference(MODE_GUID)),
    ))
    .record()
}

fn paint_port() -> TestPort {
    TestPort::new("hardpoint_paint")
        .tags("", "Fixture")
        .item_type("Paints", std::iter::empty::<&str>())
}
