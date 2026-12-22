// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{TestEntity, TestLoadout, TestLoadoutEntry, TestPort};
use serde_json::{Value, json};

use super::{
    ATTACHMENT_CLASS, BASE, MISSING_ALIASES, MISSING_IMPLEMENTATION, SHIP_PATH, TestResult,
    assert_refused, loadouts_in_catalog, open_pair, publish, readable_entry,
    ship_with_class_attachment, verify_marked_port_inventory,
};

#[test]
fn missing_vehicle_source_preserves_an_unresolved_class_attachment() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let folder = scratch.path();
    let archive = open_pair(
        folder,
        &ship_with_class_attachment(),
        readable_entry(BASE),
        &[],
    )?;
    let catalog = publish(folder, &archive)?;
    let [loadout, _] = loadouts_in_catalog(&catalog)? else {
        return Err("expected both physical Loadout rows".into());
    };
    verify_marked_port_inventory(
        loadout,
        &json!({"kind": "vehicleImplementation", "paths": MISSING_ALIASES}),
        &["unknown_class", "vehicle_implementation"],
    );
    let port = &loadout["ports"][0];
    assert_eq!(port["unresolved"], "unknown_class");
    assert_eq!(port["source"], "loadout");
    assert_eq!(
        port["itemClassName"],
        json!({"state": "present", "value": ATTACHMENT_CLASS, "containsEncryptedSource": false})
    );
    Ok(())
}

#[test]
fn observed_item_mounts_keep_the_physical_vehicle_join_despite_a_missing_implementation()
-> TestResult {
    const INSTALLED: u128 = 3;
    const UNDECLARED_PORT_TARGET: u128 = 5;
    let host = TestEntity::new(1, "FixtureShip", format!("{SHIP_PATH}.xml"))
        .vehicle(MISSING_IMPLEMENTATION, "")
        .port(TestPort::new("left_mount").flags("$editable $swaponly invisible"))
        .port(TestPort::new("right_mount").flags("$uneditable"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::reference("left_mount", INSTALLED),
            TestLoadoutEntry::reference("right_mount", INSTALLED),
            TestLoadoutEntry::reference("undeclared", UNDECLARED_PORT_TARGET),
        ]));
    let parts = [
        (INSTALLED, "FixtureInstalledTurret"),
        (4, "FixtureSpareTurret"),
        (UNDECLARED_PORT_TARGET, "FixtureWithoutFlags"),
    ]
    .map(|(guid, class)| {
        TestEntity::new(
            guid,
            class,
            format!("libs/foundry/records/entities/scitem/ships/turret/{class}.xml"),
        )
        .attach_type("Turret")
    });
    let scratch = tempfile::tempdir()?;
    let archive = open_pair(scratch.path(), &host, readable_entry(BASE), &parts)?;
    let document = publish(scratch.path(), &archive)?;
    verify_item_mounts(&document)
}

fn verify_item_mounts(document: &Value) -> TestResult {
    let [mounted, spare, without_flags] = document["catalog"]["items"]
        .as_array()
        .ok_or("physical Items")?
        .as_slice()
    else {
        return Err("expected three physical Items".into());
    };
    let [host, _] = loadouts_in_catalog(document)? else {
        return Err("expected both physical vehicles".into());
    };
    assert!(host.get("portInventoryMissingSource").is_some());
    let mounted_counts = &mounted["defaultMountEditability"];
    assert_eq!(mounted_counts["state"], "present");
    assert_eq!(mounted_counts["containsEncryptedSource"], false);
    verify_missing_flags(host, without_flags)?;
    let left = &host["ports"][0];
    assert_eq!(left["visibility"]["value"], "invisible");
    assert_eq!(
        left["mountFlags"]["value"],
        json!({
            "editability": "editable", "swapOnly": true, "unknownWords": []
        })
    );
    let counts = &mounted_counts["value"];
    assert_eq!(counts["editable"], 1);
    assert_eq!(counts["uneditable"], 1);
    assert_eq!(counts["swapOnly"], 1);
    assert_eq!(counts["vehicleRecordCount"], 1);
    let [vehicle] = counts["byVehicle"]
        .as_array()
        .ok_or("mounting vehicles")?
        .as_slice()
    else {
        return Err("expected the single mounting vehicle".into());
    };
    assert_eq!(vehicle["vehicleGuid"], host["entityGuid"]["value"]);
    assert_eq!(
        vehicle["vehicleRecordIndex"],
        host["sourceRecordIndex"]["value"]
    );
    assert_eq!(vehicle["editable"], 1);
    assert_eq!(vehicle["uneditable"], 1);
    assert_eq!(vehicle["swapOnly"], 1);
    assert_eq!(
        host["ports"][0]["itemGuid"]["value"],
        mounted["guid"]["value"]
    );
    let spare_counts = &spare["defaultMountEditability"];
    assert_eq!(spare_counts["state"], "present");
    assert_eq!(spare_counts["containsEncryptedSource"], false);
    assert_eq!(spare_counts["value"]["uneditable"], 0);
    assert_eq!(spare_counts["value"]["vehicleRecordCount"], 0);
    assert_eq!(spare_counts["value"]["byVehicle"], json!([]));
    Ok(())
}

fn verify_missing_flags(host: &Value, without_flags: &Value) -> TestResult {
    let unknown = &without_flags["defaultMountEditability"];
    assert_eq!(unknown["state"], "present");
    assert_eq!(unknown["value"]["absentFlags"], 1);
    assert_eq!(unknown.get("containsEncryptedSource"), Some(&Value::Null));
    let port = host["ports"]
        .as_array()
        .ok_or("host ports")?
        .iter()
        .find(|port| port["itemGuid"]["value"] == without_flags["guid"]["value"])
        .ok_or("mount without a port declaration")?;
    assert_eq!(port["itemGuid"]["containsEncryptedSource"], false);
    assert_eq!(port["flags"]["state"], "absent");
    assert_eq!(port["mountFlags"], port["flags"]);
    assert_eq!(
        port["flags"].get("containsEncryptedSource"),
        Some(&Value::Null)
    );
    Ok(())
}

#[test]
fn missing_vehicle_source_does_not_admit_an_ambiguous_attachment() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let folder = scratch.path();
    let parts = [(3, "part_one"), (4, "part_two")]
        .map(|(id, stem)| TestEntity::new(id, ATTACHMENT_CLASS, format!("synthetic/{stem}.xml")));
    let ship = ship_with_class_attachment();
    let archive = open_pair(folder, &ship, readable_entry(BASE), &parts)?;
    let expected = "the selected data is incomplete at loadouts";
    assert_refused(folder, &archive, expected)
}
