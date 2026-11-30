// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::{Path, PathBuf};

use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestLoadout, TestLoadoutEntry, TestPort, TestValue,
};

use super::{ALPHA_XML, CONTAINER_OPEN, GUN, SNUB, XML_DIR, database, item, ship};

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
