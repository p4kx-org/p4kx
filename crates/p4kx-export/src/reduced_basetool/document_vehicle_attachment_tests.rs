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
    let host = TestEntity::new(1, "FixtureShip", format!("{SHIP_PATH}.xml"))
        .vehicle(MISSING_IMPLEMENTATION, "")
        .port(TestPort::new("left_mount").flags("$editable $swaponly"))
        .port(TestPort::new("right_mount").flags("$uneditable"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::reference("left_mount", INSTALLED),
            TestLoadoutEntry::reference("right_mount", INSTALLED),
        ]));
    let parts = [
        (INSTALLED, "FixtureInstalledTurret"),
        (4, "FixtureSpareTurret"),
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
    let [mounted, spare] = document["catalog"]["items"]
        .as_array()
        .ok_or("physical Items")?
        .as_slice()
    else {
        return Err("expected the installed and spare Items".into());
    };
    let [host, _] = loadouts_in_catalog(document)? else {
        return Err("expected both physical vehicles".into());
    };
    assert!(host.get("portInventoryMissingSource").is_some());
    let mounted_counts = &mounted["defaultMountEditability"];
    assert_eq!(mounted_counts["state"], "present");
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
