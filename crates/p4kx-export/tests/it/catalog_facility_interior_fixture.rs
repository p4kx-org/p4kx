// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, CryXmlByteOrder, CryXmlSignature, DataForgeBuilder, TestChunkFile,
    TestContainer, TestElement, TestEntity, TestEntry, TestInstance, TestLoadout, TestLoadoutEntry,
    TestObjectContainer, TestPort, TestRecord, TestStruct, TestType, TestValue,
};

use crate::commodity_v3_fixture::{self as common, TestResult};

#[path = "catalog_facility_model_fixture.rs"]
mod model;
use model::{model_entries, uses_model};

pub(super) const SHIP: u128 = 0x1063_0520;
pub(super) const SEAT: u128 = 0x1063_0521;
const MODULE: u128 = 0x1063_0522;
pub(super) const ROOM: &str = r"ObjectContainers\Ships\Fixture\interior.socpak";
pub(super) const DESCRIPTOR: &str = "interior.xml";
pub(super) const STREAM: &str = "interior_room.soc";
pub(super) const CHILD: &str = "fixture_child";
pub(super) const CHILD_STREAM: &str = "child_room.soc";
pub(super) const MODEL: &str = "Objects/Fixture/room_hull.cgf";

#[derive(Clone, Copy)]
pub(super) enum Case {
    Direct,
    Devices,
    RoomCrafter,
    MountedCrafter,
    Gateway,
    RepeatedStream,
    NestedChildren,
    ChildFaults,
    ItemRooms,
    VisitorRoots,
    ShipFrame,
    HelperFrame,
    HelperAtOrigin,
    HelperRepeatsRotation,
    MissingHelper,
    AmbiguousHelper,
    AmbiguousModel,
    InvalidOffset,
    MissingOffset,
    MissingStreamAndChild,
    AmbiguousStream,
    AmbiguousClass,
    UnreadableClass,
    LossyDescriptor,
    UnexpectedDescriptorRoot,
    LossyChunk,
}

pub(super) fn archive(case: Case) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("fixture_soc_facilities.p4k");
    let descriptor = descriptor(case)?;
    let mut room = TestContainer::new()
        .entry(TestEntry::stored(DESCRIPTOR, descriptor))
        .entry(TestEntry::stored(STREAM, soc(case)?))
        .entry(TestEntry::stored("unselected.soc", b"not a named stream"));
    if matches!(case, Case::AmbiguousStream) {
        room = room.entry(TestEntry::stored(STREAM.to_ascii_uppercase(), soc(case)?));
    }
    if matches!(
        case,
        Case::NestedChildren | Case::ChildFaults | Case::ShipFrame
    ) {
        let child = TestObjectContainer::new(CHILD).stream(CHILD_STREAM);
        let child = if matches!(case, Case::NestedChildren) {
            child.child(ROOM, [0.0; 3], [1.0, 0.0, 0.0, 0.0])
        } else {
            child
        }
        .cryxml();
        let pak = TestContainer::new()
            .entry(TestEntry::stored(format!("{CHILD}.xml"), child))
            .entry(TestEntry::stored(CHILD_STREAM, soc(case)?))
            .build();
        room = room.entry(TestEntry::stored(format!("{CHILD}.socpak"), pak));
    }
    if matches!(case, Case::ChildFaults) {
        room = room
            .entry(TestEntry::stored("ambiguous.socpak", b"first entry"))
            .entry(TestEntry::stored("AMBIGUOUS.SOCPAK", b"second entry"));
    }
    let room = TestEntry::stored(format!(r"Data\{ROOM}"), room.build());
    let room = if uses_model(case) {
        room
    } else {
        room.encrypted()
    };
    let archive = ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database(case).build()))
        .entry(room)
        .entry(TestEntry::stored(
            "Data/Libs/CosmoTools/LayerRecovery/LayerBackups.xml",
            b"<LayerBackups/>",
        ));
    let archive = if matches!(case, Case::NestedChildren) {
        archive.entry(TestEntry::stored(
            format!("{CHILD}.socpak"),
            b"unselected outer decoy",
        ))
    } else {
        archive
    };
    model_entries(archive, case).write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok((folder, archive))
}

fn descriptor(case: Case) -> TestResult<Vec<u8>> {
    let mut descriptor = if matches!(case, Case::UnexpectedDescriptorRoot) {
        format!("<Unrelated><StreamingOCs><OC name='{STREAM}'/></StreamingOCs></Unrelated>")
            .into_bytes()
    } else {
        let room = TestObjectContainer::new("interior").stream(STREAM);
        match case {
            Case::RepeatedStream => room.stream(STREAM),
            Case::NestedChildren | Case::ShipFrame => room
                .child(CHILD, [2.0, 3.0, 4.0], [0.0, 0.0, 0.0, 1.0])
                .child(CHILD, [10.0, 3.0, 4.0], [0.0, 0.0, 0.0, 1.0]),
            Case::ChildFaults => room
                .raw_child(&[("name", CHILD), ("pos", "bad,3,4"), ("rot", "0,0,0,1")])
                .raw_child(&[("name", "ambiguous")])
                .raw_child(&[("name", "../skip")])
                .raw_child(&[("name", "first"), ("NAME", "second")]),
            Case::MissingStreamAndChild => {
                room.stream("missing.soc")
                    .child("missing_child", [0.0; 3], [1.0, 0.0, 0.0, 0.0])
            }
            _ => room,
        }
        .cryxml()
    };
    if matches!(case, Case::LossyDescriptor) {
        break_string(&mut descriptor, STREAM.as_bytes())?;
    }
    Ok(descriptor)
}

#[path = "catalog_facility_device_fixture.rs"]
mod devices;

fn device_database(case: Case) -> DataForgeBuilder {
    let ship = TestEntity::new(
        SHIP,
        "FixtureHost",
        "libs/foundry/records/entities/spaceships/fixture_host.xml",
    )
    .vehicle("", "")
    .object_container(ROOM, "", [0.0; 3], [0.0; 3]);
    let ship = if matches!(case, Case::RoomCrafter) {
        ship
    } else {
        ship.port(TestPort::new("mounted"))
            .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                "mounted", MODULE,
            )]))
    };
    let ship = if matches!(case, Case::RoomCrafter | Case::MountedCrafter) {
        ship
    } else {
        ship.object_container(ROOM, "", [5.0, 0.0, 0.0], [0.0; 3])
    };
    let mounted = TestEntity::new(
        MODULE,
        "FixtureMounted",
        "libs/foundry/records/entities/scitem/fixture/mounted.xml",
    )
    .attach_type("Misc")
    .component(TestValue::Struct(TestInstance::new(devices::CRAFTER)));
    let path = match case {
        Case::Gateway => "libs/foundry/records/transportsystem/gatewayperipherals/fixture.xml",
        _ => "libs/foundry/records/entities/scitem/fixture/interior.xml",
    };
    let interior = devices::panel(SEAT, path);
    devices::schema()
        .record(ship.record())
        .record(mounted.record())
        .record(match case {
            Case::UnreadableClass => interior.with_instance_index(u16::MAX),
            _ => interior,
        })
}

fn database(case: Case) -> DataForgeBuilder {
    match case {
        Case::Devices
        | Case::RoomCrafter
        | Case::MountedCrafter
        | Case::Gateway
        | Case::UnreadableClass => device_database(case),
        _ => seat_database(case),
    }
}

fn seat_database(case: Case) -> DataForgeBuilder {
    const COMPONENT: &str = "SCItemSeatParams";
    const SEAT_TYPE: &str = "SeatTypes";
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .enumeration(SEAT_TYPE, ["FixtureSeat"])
        .structure(
            TestStruct::new(COMPONENT)
                .parent("DataForgeComponentParams")
                .field("seatType", TestType::Enum(SEAT_TYPE.to_owned())),
        )
        .record(ship(case))
        .record(
            TestEntity::new(
                SEAT,
                "FixtureInteriorSeat",
                "libs/foundry/records/entities/scitem/fixture/interior_seat.xml",
            )
            .attach_type("Misc")
            .component(TestValue::Struct(
                TestInstance::new(COMPONENT).value("seatType", TestValue::text("FixtureSeat")),
            ))
            .record(),
        );
    if matches!(case, Case::MissingOffset) {
        return database.structure(
            TestStruct::new("SVehicleObjectContainerParams")
                .field("fileName", TestType::String)
                .field("boneName", TestType::String),
        );
    }
    if matches!(case, Case::ItemRooms | Case::VisitorRoots) {
        let database = database.record(
            TestEntity::new(
                MODULE,
                "FixtureRoomModule",
                "libs/foundry/records/entities/scitem/fixture/room_module.xml",
            )
            .attach_type("Misc")
            .item_container(ROOM)
            .record(),
        );
        return if matches!(case, Case::VisitorRoots) {
            visitor_roots(database)
        } else {
            database
        };
    }
    if matches!(case, Case::AmbiguousClass) {
        return database
            .structure(TestStruct::new("FixtureUnselectedRecord"))
            .record(TestRecord::new(
                SEAT,
                "FixtureUnselectedRecord",
                "FixtureUnselectedRecord.Duplicate",
                "libs/foundry/records/fixture/duplicate.xml",
            ));
    }
    database
}

fn visitor_roots(database: DataForgeBuilder) -> DataForgeBuilder {
    database
        .record(
            TestEntity::new(
                0x1063_0510,
                "FixtureDirectInteriorHost",
                "libs/foundry/records/entities/spaceships/fixture_direct_interior_host.xml",
            )
            .vehicle("", "")
            .object_container(ROOM, "", [2.0, 0.0, 0.0], [0.0; 3])
            .record(),
        )
        .record(
            TestEntity::new(
                0x1063_0511,
                "FixtureEmptyInteriorHost",
                "libs/foundry/records/entities/spaceships/fixture_empty_interior_host.xml",
            )
            .vehicle("", "")
            .record(),
        )
        .record(
            TestEntity::new(
                0x1063_0512,
                "FixtureMissingInteriorHost",
                "libs/foundry/records/entities/spaceships/fixture_missing_interior_host.xml",
            )
            .vehicle("", "")
            .object_container(
                r"ObjectContainers\Ships\Fixture\missing.socpak",
                "",
                [0.0; 3],
                [0.0; 3],
            )
            .record(),
        )
}

fn ship(case: Case) -> TestRecord {
    let ship = TestEntity::new(
        SHIP,
        "FixtureInteriorHost",
        "libs/foundry/records/entities/spaceships/fixture_interior_host.xml",
    )
    .vehicle("", "");
    if matches!(case, Case::ItemRooms | Case::VisitorRoots) {
        let ports = ["left_room", "right_room"];
        let ship = if matches!(case, Case::VisitorRoots) {
            ship.object_container(ROOM, "", [5.0, 0.0, 0.0], [0.0; 3])
        } else {
            ship
        };
        return ship
            .port(TestPort::new(ports[0]))
            .port(TestPort::new(ports[1]))
            .loadout(TestLoadout::Manual(
                ports
                    .into_iter()
                    .map(|port| TestLoadoutEntry::reference(port, MODULE))
                    .collect(),
            ))
            .record();
    }
    let (bone, position, rotation) = match case {
        Case::HelperRepeatsRotation => ("fixture_room_bone", [0.0; 3], [-108.387, 0.0, 0.0]),
        Case::ShipFrame => ("", [10.0, 20.0, 30.0], [0.0, 0.0, 90.0]),
        Case::InvalidOffset => ("", [f32::INFINITY, 20.0, 30.0], [0.0; 3]),
        Case::MissingOffset => ("", [10.0, 20.0, 30.0], [0.0; 3]),
        _ => ("fixture_room_bone", [10.0, 20.0, 30.0], [0.0; 3]),
    };
    let ship = if uses_model(case) {
        ship.geometry(MODEL, None)
    } else {
        ship
    };
    ship.object_container(ROOM, bone, position, rotation)
        .record()
}

fn soc(case: Case) -> TestResult<Vec<u8>> {
    let class = common::guid(if matches!(case, Case::RoomCrafter) {
        MODULE
    } else {
        SEAT
    });
    let entity = |name: &str, position: &str| {
        let entity = TestElement::new("Entity")
            .attribute("Name", name)
            .attribute("EntityClass", "EntityComponent")
            .attribute("EntityClassGUID", &class)
            .attribute("Pos", position)
            .attribute("Rotate", "1,0,0,0")
            .attribute("Scale", "1,1,1");
        if matches!(case, Case::Devices) {
            entity.attribute(
                "EntityCryGUID",
                common::guid(if name == "seat_valid" { 91 } else { 92 }),
            )
        } else {
            entity
        }
    };
    let entities = TestElement::new("Entities");
    let entities = match case {
        Case::RoomCrafter => entities.child(entity("workstation", "1,2,3")),
        Case::MountedCrafter => entities,
        _ => entities
            .child(entity("seat_valid", "1,2,3").child(geometry()))
            .child(TestElement::new("Metadata"))
            .child(entity("seat_invalid", "bad,0,0")),
    };
    let mut xml = entities.to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
    if matches!(case, Case::LossyChunk) {
        break_string(&mut xml, b"seat_valid")?;
    }
    Ok(TestChunkFile::crch()
        .chunk(0x0001, 5, vec![0; 4])
        .chunk(0x0004, 3, xml)
        .bytes())
}

fn break_string(bytes: &mut [u8], original: &[u8]) -> TestResult {
    let offset = bytes
        .windows(original.len())
        .position(|field| field == original)
        .ok_or("the encoded fixture string")?;
    *bytes.get_mut(offset).ok_or("the original fixture byte")? = 0xff;
    Ok(())
}

fn geometry() -> TestElement {
    TestElement::new("PropertiesDataCore").child(TestElement::new("EntityGeometryResource").child(
        TestElement::new("Geometry").child(
            TestElement::new("Geometry").child(
                TestElement::new("Geometry").attribute("path", "objects/fixture/unread.cgf"),
            ),
        ),
    ))
}
