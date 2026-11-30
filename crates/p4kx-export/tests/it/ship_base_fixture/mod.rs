// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! A synthetic Archive with ships, cargo grids, a docked vehicle and vehicle implementations.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use p4kx_export::{BuiltShipBase, Filter, ShipBase, ShipBaseOptions};
use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestCapacity, TestEntity, TestEntry, TestLoadout,
    TestLoadoutEntry, TestPort, TestValue, closed_container_record, entity_schema,
    open_container_record,
};

/// Builds the standard fixture with the public Ship Base API.
pub(crate) fn build(filter: Option<&Filter>) -> Result<BuiltShipBase, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let archive =
        Archive::open_with_key(write_archive(dir.path())?, Some(p4kx_testkit::test_key()))?;
    let mut options = ShipBaseOptions::new(UNIX_EPOCH + Duration::from_secs(1_792_000_000));
    options.filter = filter;
    Ok(p4kx_export::build_ship_base(&archive, &options)?)
}

/// Finds the fixture's Ship row by its original Record GUID.
pub(crate) fn ship_by_guid(built: &BuiltShipBase, guid: u128) -> Result<&ShipBase, Box<dyn Error>> {
    let text = format!("{guid:032x}");
    let wanted = format!(
        "{}-{}-{}-{}-{}",
        &text[0..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..32]
    );
    built
        .ships()
        .iter()
        .find(|ship| ship.guid.to_string() == wanted)
        .ok_or_else(|| format!("no ship {wanted}").into())
}

pub(crate) const ALPHA: u128 = 0x10;
pub(crate) const BETA: u128 = 0x11;
pub(crate) const GROUND: u128 = 0x12;
pub(crate) const BROKEN: u128 = 0x13;
const DUMMY: u128 = 0x14;
pub(crate) const TEMP: u128 = 0x1A;
pub(crate) const DISPLAY: u128 = 0x1B;
pub(crate) const GUN_DISPLAY: u128 = 0x27;
pub(crate) const MIXED: u128 = 0x15;
pub(crate) const UNKNOWN: u128 = 0x16;
pub(crate) const ROLLING: u128 = 0x17;
pub(crate) const CAR: u128 = 0x18;
pub(crate) const HUGE: u128 = 0x19;
const GRID_NONFINITE: u128 = 0x25;
const GRID_NEGATIVE: u128 = 0x26;
const CONTAINER_NONFINITE: u128 = 0x32;
const CONTAINER_NEGATIVE: u128 = 0x33;
const GRID_OPEN: u128 = 0x20;
const GRID_CLOSED: u128 = 0x21;
const GRID_TEMPLATE: u128 = 0x22;
const GUN: u128 = 0x23;
const SNUB: u128 = 0x24;
const CONTAINER_OPEN: u128 = 0x30;
const CONTAINER_CLOSED: u128 = 0x31;
const NO_CONTAINER_SHIP: u128 = 0x1C;
const GRID_NO_CONTAINER: u128 = 0x28;
const UNREADABLE_SIZE_SHIP: u128 = 0x29;
const LOADOUT_IDENTITY_SHIP: u128 = 0x2A;
const XML_LOADOUT_IDENTITY_SHIP: u128 = 0x2B;
const DANGLING_LOADOUT_TARGET: u128 = 0x2C;
const ROUTE_LOADOUT_SHIP: u128 = 0x2D;
const ROUTE_LOADOUT_PARENT: u128 = 0x2E;
const NON_ENTITY_LOADOUT_SHIP: u128 = 0x2F;
const UNREADABLE_BODY_LOADOUT_SHIP: u128 = 0x34;
const UNREADABLE_BODY_ATTACHMENT: u128 = 0x35;

const IDENTITY_LOADOUT_FILE: &str = "Data/Synthetic/ship-base-identity.xml";
const IDENTITY_LOADOUT_ITEMS_FILE: &str = "Data/synthetic/ship-base-identity-items.xml";
const ROUTE_LOADOUT_FILE: &str = "Data/synthetic/ship-base-route.xml";
pub(crate) const ROUTE_LOADOUT_XML: &str = r#"<Loadout><Items>
  <Item portName="parent" itemName="ACME_RouteParent"/>
</Items></Loadout>"#;
pub(crate) const IDENTITY_LOADOUT_INCLUDE_XML: &str = r#"<Loadout><Loadouts>
  <Include loadout="synthetic/ship-base-identity-items.xml"/>
</Loadouts></Loadout>"#;
pub(crate) const IDENTITY_LOADOUT_XML: &str = r#"<Loadout><Items>
  <Item portName="mount" itemName="ACME_Gun"/>
  <Item portName="missing" itemName="NoSuchXmlIdentityClass"/>
</Items></Loadout>"#;

const SHIPS: &str = "libs/foundry/records/entities/spaceships";
const GROUND_VEHICLES: &str = "libs/foundry/records/entities/groundvehicles";
const ITEMS: &str = "libs/foundry/records/entities/scitem/ships";
const XML_DIR: &str = "Data\\Scripts\\Entities\\Vehicles\\Implementations\\Xml\\";
const DEFINITION_DIR: &str = "Scripts/Entities/Vehicles/Implementations/Xml";

pub(crate) const ALPHA_XML: &str = r#"<Vehicle name="ACME_Alpha">
  <Parts>
    <Part name="hull" class="Animated" mass="1000" damageMax="500">
      <DamageBehaviors>
        <DamageBehavior damageRatioMin="0.5"><Group name="Destroy"/></DamageBehavior>
      </DamageBehaviors>
      <Parts>
        <Part name="wing" id="wingId" class="Animated" mass="200" damageMax="100" detachRatio="0.25"/>
        <Part name="hardpoint_gun" class="ItemPort" mass="10" damageMax="40">
          <ItemPort flags="$uneditable"/>
        </Part>
      </Parts>
    </Part>
  </Parts>
  <Modifications>
    <Modification name="Heavy" patchFile="Modifications/ACME_Alpha_Heavy">
      <Elems><Elem idRef="wingId" name="damageMax" value="150"/></Elems>
    </Modification>
  </Modifications>
</Vehicle>"#;

const HEAVY: &str = r#"<Modifications>
  <Part id="wingId" name="wing" class="Animated" mass="260" damageMax="120"/>
</Modifications>"#;

fn definition(name: &str) -> String {
    format!("{DEFINITION_DIR}/{name}.xml")
}

fn ship(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(guid, class, format!("{SHIPS}/{}.xml", class.to_lowercase()))
}

fn ground(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("{GROUND_VEHICLES}/{}.xml", class.to_lowercase()),
    )
}

const ROLLER_XML: &str = r#"<Vehicle name="ACME_Roller">
  <Parts>
    <Part name="hull" class="Animated" mass="800" damageMax="300">
      <Parts>
        <Part name="wheel_left" class="SubPartWheel" mass="20"/>
        <Part name="wheel_right" class="SubPartWheel" mass="20"/>
      </Parts>
    </Part>
  </Parts>
</Vehicle>"#;

fn item(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(guid, class, format!("{ITEMS}/{}.xml", class.to_lowercase()))
}

fn loadout() -> TestLoadout {
    TestLoadout::Manual(vec![
        TestLoadoutEntry::class("grid_main", "ACME_Grid_Open"),
        TestLoadoutEntry::class("grid_aux", "ACME_Grid_Closed"),
        TestLoadoutEntry::class("grid_old", "ACME_Grid_template"),
        TestLoadoutEntry::class("gun", "ACME_Gun"),
        TestLoadoutEntry::class("hangar", "ACME_Snub"),
        TestLoadoutEntry::class("lost", "NoSuchClass"),
    ])
}

fn entities() -> Vec<TestEntity> {
    vec![
        ship(ALPHA, "ACME_Alpha")
            .size(3)
            .vehicle(definition("ACME_Alpha"), "")
            .loadout(loadout()),
        ship(BETA, "ACME_Beta")
            .size(4)
            .vehicle(definition("ACME_Alpha"), "Heavy")
            .loadout(loadout()),
        ground(GROUND, "ACME_Ground").physics_mass(5400.0),
        ship(ROLLING, "ACME_Rolling").vehicle(definition("ACME_Roller"), ""),
        ground(CAR, "ACME_Car").vehicle(definition("ACME_Roller"), ""),
        ship(BROKEN, "ACME_Broken").vehicle(definition("ACME_Broken"), ""),
        ship(HUGE, "ACME_Huge")
            .physics_mass(3000.0)
            .vehicle(definition("ACME_Huge"), ""),
        ship(DUMMY, "ACME_Dummy_Ship"),
        ship(TEMP, "ACME_Alpha_Temp").vehicle(definition("ACME_Alpha"), ""),
        ship(DISPLAY, "ACME_Beta_Display").vehicle(definition("ACME_Alpha"), "Heavy"),
        item(GUN_DISPLAY, "ACME_Gun_Display").attach_type("WeaponGun"),
        ship(MIXED, "ACME_Mixed").loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::class("grid_nonfinite", "ACME_Grid_Nonfinite"),
            TestLoadoutEntry::class("grid_negative", "ACME_Grid_Negative"),
            TestLoadoutEntry::class("grid_ok", "ACME_Grid_Open"),
        ])),
        ship(UNKNOWN, "ACME_Unknown")
            .vehicle(definition("ACME_Flat"), "")
            .loadout(TestLoadout::Manual(vec![
                TestLoadoutEntry::class("grid_nonfinite", "ACME_Grid_Nonfinite"),
                TestLoadoutEntry::class("grid_negative", "ACME_Grid_Negative"),
            ])),
        item(GRID_NONFINITE, "ACME_Grid_Nonfinite")
            .attach_type("CargoGrid")
            .container(CONTAINER_NONFINITE),
        item(GRID_NEGATIVE, "ACME_Grid_Negative")
            .attach_type("CargoGrid")
            .container(CONTAINER_NEGATIVE),
        item(GRID_OPEN, "ACME_Grid_Open")
            .attach_type("CargoGrid")
            .container(CONTAINER_OPEN),
        item(GRID_CLOSED, "ACME_Grid_Closed")
            .attach_type("CargoGrid")
            .container(CONTAINER_CLOSED),
        item(GRID_TEMPLATE, "ACME_Grid_template")
            .attach_type("CargoGrid")
            .container(CONTAINER_OPEN),
        item(GUN, "ACME_Gun").attach_type("WeaponGun"),
        item(SNUB, "ACME_Snub")
            .attach_type("NOITEM_Vehicle_Snub")
            .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
                "snub_grid",
                "ACME_Grid_Open",
            )])),
    ]
}

fn database() -> DataForgeBuilder {
    entities().iter().fold(
        entity_schema(DataForgeBuilder::new())
            .record(open_container_record(
                CONTAINER_OPEN,
                "grid_open",
                [2.5, 5.0, 2.5],
            ))
            .record(closed_container_record(
                CONTAINER_CLOSED,
                "grid_closed",
                TestCapacity::Centi(250),
            ))
            .record(open_container_record(
                CONTAINER_NONFINITE,
                "grid_nonfinite",
                [f32::INFINITY, 2.5, 2.5],
            ))
            .record(open_container_record(
                CONTAINER_NEGATIVE,
                "grid_negative",
                [-2.5, 5.0, -2.5],
            )),
        |builder, entity| builder.record(entity.record()),
    )
}

/// Writes the fixture Archive into `dir` and returns its path.
pub(crate) fn write_archive(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data\\Game2.dcb", database().build()).encrypted())
        .entry(TestEntry::zstd(
            format!("{XML_DIR}ACME_Alpha.xml"),
            ALPHA_XML.as_bytes().to_vec(),
        ))
        .entry(TestEntry::zstd(
            format!("{XML_DIR}Modifications\\ACME_Alpha_Heavy.xml"),
            HEAVY.as_bytes().to_vec(),
        ))
        .entry(TestEntry::zstd(
            format!("{XML_DIR}ACME_Roller.xml"),
            ROLLER_XML.as_bytes().to_vec(),
        ))
        .entry(TestEntry::zstd(
            format!("{XML_DIR}ACME_Flat.xml"),
            br#"<Vehicle name="ACME_Flat"><Parts><Part name="hull" class="Animated" mass="10"/></Parts></Vehicle>"#.to_vec(),
        ))
        .entry(TestEntry::zstd(
            format!("{XML_DIR}ACME_Huge.xml"),
            br#"<Vehicle name="ACME_Huge"><Parts><Part name="hull" class="Animated" mass="1e305" damageMax="1e305"/></Parts></Vehicle>"#.to_vec(),
        ))
        .entry(TestEntry::zstd(
            format!("{XML_DIR}ACME_Broken.xml"),
            b"CryXmlB\0not really".to_vec(),
        ))
        .write_to(&path)?;
    Ok(path)
}

/// Writes an Archive whose DataForge is plain and whose vehicle file of `ACME_Alpha` is
/// encrypted, so that the ship base needs the Archive key for it.
pub(crate) fn write_encrypted_vehicle_archive(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data\\Game2.dcb", database().build()))
        .entry(
            TestEntry::zstd(
                format!("{XML_DIR}ACME_Alpha.xml"),
                ALPHA_XML.as_bytes().to_vec(),
            )
            .encrypted(),
        )
        .write_to(&path)?;
    Ok(path)
}

/// Writes a clear containing Entry around mixed vehicle and DataForge inputs.
pub(crate) fn write_nested_vehicle_provenance_archive(
    dir: &Path,
) -> Result<PathBuf, Box<dyn Error>> {
    let inner = ArchiveBuilder::v2()
        .entry(TestEntry::stored(
            "Data\\Game2.dcb",
            vehicle_provenance_database().build(),
        ))
        .entry(TestEntry::stored(ROUTE_LOADOUT_FILE, ROUTE_LOADOUT_XML.as_bytes()).encrypted())
        .entry(
            TestEntry::stored(
                IDENTITY_LOADOUT_FILE,
                IDENTITY_LOADOUT_INCLUDE_XML.as_bytes(),
            )
            .encrypted(),
        )
        .entry(TestEntry::stored(
            IDENTITY_LOADOUT_ITEMS_FILE,
            IDENTITY_LOADOUT_XML.as_bytes(),
        ))
        .entry(
            TestEntry::stored(format!("{XML_DIR}ACME_Alpha.xml"), ALPHA_XML.as_bytes()).encrypted(),
        );
    let path = dir.join("Data.p4k");
    ArchiveBuilder::v2()
        .entry(TestEntry::stored("nested.pak", inner.build()))
        .write_to(&path)?;
    Ok(path)
}

fn unreadable_body_database() -> DataForgeBuilder {
    database()
        .record(
            ship(UNREADABLE_BODY_LOADOUT_SHIP, "ACME_UnreadableBodyLoadout")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::reference("first", UNREADABLE_BODY_ATTACHMENT),
                    TestLoadoutEntry::reference("second", UNREADABLE_BODY_ATTACHMENT),
                ]))
                .record(),
        )
        .record(
            item(UNREADABLE_BODY_ATTACHMENT, "ACME_UnreadableBodyAttachment")
                .attach_type("WeaponGun")
                .record()
                .with_instance_index(u16::MAX),
        )
}

fn vehicle_provenance_database() -> DataForgeBuilder {
    let invalid_component = [(u32::MAX - 1).to_le_bytes(), 0_u32.to_le_bytes()].concat();
    unreadable_body_database()
        .record(
            ship(NON_ENTITY_LOADOUT_SHIP, "ACME_NonEntityLoadout")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::reference("first", CONTAINER_OPEN),
                    TestLoadoutEntry::reference("second", CONTAINER_OPEN),
                ]))
                .record(),
        )
        .record(
            ship(LOADOUT_IDENTITY_SHIP, "ACME_LoadoutIdentity")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::reference("first", GUN),
                    TestLoadoutEntry::reference("second", GUN),
                    TestLoadoutEntry::class("unknown", "NoSuchIdentityClass"),
                    TestLoadoutEntry::reference("dangling", DANGLING_LOADOUT_TARGET),
                ]))
                .port(TestPort::new("factory").default_item(GUN))
                .record(),
        )
        .record(
            ship(XML_LOADOUT_IDENTITY_SHIP, "ACME_XmlLoadoutIdentity")
                .loadout(TestLoadout::Xml(IDENTITY_LOADOUT_FILE.to_owned()))
                .record(),
        )
        .record(
            ship(ROUTE_LOADOUT_SHIP, "ACME_LoadoutRoute")
                .loadout(TestLoadout::Xml(ROUTE_LOADOUT_FILE.to_owned()))
                .record(),
        )
        .record(
            item(ROUTE_LOADOUT_PARENT, "ACME_RouteParent")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::reference("child", GUN),
                    TestLoadoutEntry::reference("dock", SNUB),
                ]))
                .record(),
        )
        .record(
            ship(UNREADABLE_SIZE_SHIP, "ACME_UnreadableSize")
                .component(TestValue::Raw(invalid_component))
                .record(),
        )
        .record(
            ship(NO_CONTAINER_SHIP, "ACME_NoContainer")
                .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
                    "grid_no_container",
                    "ACME_Grid_NoContainer",
                )]))
                .record(),
        )
        .record(
            item(GRID_NO_CONTAINER, "ACME_Grid_NoContainer")
                .attach_type("CargoGrid")
                .record(),
        )
}
