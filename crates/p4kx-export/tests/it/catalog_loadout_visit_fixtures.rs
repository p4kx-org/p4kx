// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Guid};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestPort, entity_schema,
};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::loadouts_support;

pub(super) const UNMOUNTED_PART: &str = "ACME_Unmounted";
pub(super) const UNMOUNTED_PORT: &str = "spare_slot";

pub(super) fn shared_xml_fixture() -> TestResult<(tempfile::TempDir, Archive)> {
    let mut database = entity_schema(DataForgeBuilder::new().version(8));
    for (id, name) in [(0x31, "ACME_First"), (0x32, "ACME_Second")] {
        database = database.record(
            TestEntity::new(
                id,
                name,
                format!("libs/foundry/records/entities/spaceships/{name}.xml"),
            )
            .loadout(TestLoadout::Xml("synthetic/shared.xml".to_owned()))
            .record(),
        );
    }
    database = database.record(
        TestEntity::new(
            0x33,
            "ACME_Rack",
            "libs/foundry/records/entities/scitem/ships/rack.xml",
        )
        .attach_type("WeaponGun")
        .port(TestPort::new("nested"))
        .record(),
    );
    database = database.record(
        TestEntity::new(
            0x34,
            UNMOUNTED_PART,
            "libs/foundry/records/entities/scitem/ships/unmounted.xml",
        )
        .attach_type("WeaponGun")
        .port(TestPort::new(UNMOUNTED_PORT).sizes(1, 2))
        .record(),
    );
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .entry(TestEntry::stored(
            "Data/synthetic/shared.xml",
            r#"<Loadout><Loadouts><Include loadout="synthetic/child.xml"/></Loadouts></Loadout>"#,
        ))
        .entry(
            TestEntry::stored(
                "Data/synthetic/child.xml",
                r#"<Loadout><Items><Item portName="rack" itemName="ACME_Rack"/></Items></Loadout>"#,
            )
            .encrypted(),
        )
        .write_to(&path)?;
    Ok((
        folder,
        Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?,
    ))
}

pub(super) fn shared_guid_fixture() -> TestResult<(tempfile::TempDir, Archive, Guid)> {
    const SHARED: u128 = 0xa1;
    let guid = loadouts_support::guid(SHARED).parse()?;
    let forge = [
        (SHARED, "ACME_First"),
        (0x10, "ACME_Early"),
        (SHARED, "ACME_Second"),
    ]
    .into_iter()
    .fold(
        entity_schema(DataForgeBuilder::new()),
        |builder, (key, name)| {
            builder.record(
                TestEntity::new(
                    key,
                    name,
                    format!("libs/foundry/records/entities/spaceships/{name}.xml"),
                )
                .record(),
            )
        },
    );
    let (folder, archive) = common::open(&forge, DcbOrigin::Encrypted)?;
    Ok((folder, archive, guid))
}
