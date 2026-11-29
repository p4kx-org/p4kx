// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, ArchiveWatch};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry,
};
use serde_json::{Value, json};

use super::TestResult;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::{BasetoolCatalogOptions, CatalogFile};

const SHIP_GUID: u128 = 1;
const SHIP_CLASS: &str = "FixtureAttachmentShip";

#[test]
fn dangling_attachment_keeps_the_original_guid_and_encryption_marker() -> TestResult {
    const MISSING_GUID: u128 = 2;
    let loadout = publish_loadout(
        vec![TestLoadoutEntry::reference("missing", MISSING_GUID)],
        "dangling_reference",
    )?;
    let [port] = ports(&loadout)? else {
        return Err("expected one resolved port occurrence".into());
    };
    assert_port(port, "missing", "dangling_reference");
    assert_eq!(
        port["itemGuid"],
        encrypted_cell("00000000-0000-0000-0000-000000000002")
    );
    assert_eq!(port["itemClassName"]["state"], "absent");
    Ok(())
}

#[test]
fn cyclic_attachments_keep_the_authored_reference_or_class() -> TestResult {
    let loadout = publish_loadout(
        vec![
            TestLoadoutEntry::reference("cycle_guid", SHIP_GUID),
            TestLoadoutEntry::class("cycle_class", SHIP_CLASS),
        ],
        "cycle",
    )?;
    let [reference, class] = ports(&loadout)? else {
        return Err("expected the two cyclic port occurrences".into());
    };
    assert_port(reference, "cycle_guid", "cycle");
    assert_eq!(
        reference["itemGuid"],
        encrypted_cell("00000000-0000-0000-0000-000000000001")
    );
    assert_eq!(reference["itemClassName"]["state"], "absent");
    assert_port(class, "cycle_class", "cycle");
    assert_eq!(class["itemClassName"], encrypted_cell(SHIP_CLASS));
    assert_eq!(class["itemGuid"]["state"], "absent");
    Ok(())
}

fn assert_port(port: &Value, name: &str, issue: &str) {
    assert_eq!(port["name"], encrypted_cell(name));
    assert_eq!(port["source"], "loadout");
    assert_eq!(port["unresolved"], issue);
}

fn ports(loadout: &Value) -> TestResult<&[Value]> {
    loadout["ports"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "Loadout ports missing".into())
}

fn encrypted_cell(value: &str) -> Value {
    json!({"state": "present", "value": value, "containsEncryptedSource": true})
}

fn publish_loadout(entries: Vec<TestLoadoutEntry>, issue: &str) -> TestResult<Value> {
    let scratch = tempfile::tempdir()?;
    let directory = scratch.path();
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(
            TestEntity::new(
                SHIP_GUID,
                SHIP_CLASS,
                "libs/foundry/records/entities/spaceships/FixtureAttachmentShip.xml",
            )
            .vehicle("", "")
            .loadout(TestLoadout::Manual(entries))
            .record(),
        )
        .build();
    let input = directory.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database).encrypted())
        .write_to(&input)?;
    let archive = Archive::open_with_key(input, Some(p4kx_testkit::test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let snapshot = session.read_loadouts(CatalogRecordSelection::All, None)?;
    let [sdk_loadout] = snapshot.rows.as_slice() else {
        return Err("expected one SDK Loadout row".into());
    };
    assert_eq!(sdk_loadout.issues(), [issue]);
    assert_eq!(snapshot.coverage.incomplete_fields, [0]);

    let output = directory.join("catalog.json.zst");
    let options = BasetoolCatalogOptions::new(UNIX_EPOCH);
    let (_, file) = crate::write_basetool_catalog_file(&archive, &options, directory, || {
        CatalogFile::create(&output)
    })?;
    file.commit_if_current(&ArchiveWatch::new(&archive))?;
    let payload = zstd::decode_all(File::open(output)?)?;
    let mut document: Value = serde_json::from_slice(&payload)?;
    assert_eq!(document["catalog"]["exportHealth"]["status"], "complete");
    let rows = document["catalog"]["loadouts"]
        .as_array_mut()
        .ok_or("selected Loadouts")?;
    let [loadout] = rows.as_mut_slice() else {
        return Err("expected one physical Loadout row".into());
    };
    assert_eq!(loadout["issues"], json!([issue]));
    assert!(loadout.get("portInventoryMissingSource").is_none());
    Ok(loadout.take())
}
