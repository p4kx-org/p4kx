// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;
use std::fs::File;
use std::path::Path;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, ArchiveWatch, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry,
    TestPort,
};
use serde_json::{Value, json};

use super::TestResult;
use crate::catalog_queries::equipment::ShipSnapshot;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::{BasetoolCatalogOptions, CatalogFile};

const SHIP_PATH: &str = "libs/foundry/records/entities/spaceships/FixtureShip";
const MISSING_IMPLEMENTATION: &str =
    "Scripts/Entities/Vehicles/Implementations/Xml/Subfolder/Unbuilt.xml";
const MISSING_ALIASES: [&str; 3] = [
    MISSING_IMPLEMENTATION,
    "Scripts/Entities/Vehicles/Implementations/Xml/Unbuilt.xml",
    "Scripts/Entities/Vehicles/Implementations/Xml/FixtureShip.xml",
];
const READABLE_IMPLEMENTATION: &str =
    "Scripts/Entities/Vehicles/Implementations/Xml/FixtureReadable.xml";
const MISSING_PATCH: &str =
    "Scripts/Entities/Vehicles/Implementations/Xml/Modifications/UnbuiltPatch.xml";
const PORT_NAME: &str = "FixtureDataForgePort";
const ATTACHMENT_CLASS: &str = "FixtureUnresolvedPart";
const PRECEDING: &[u8] = b"preceding generation";
const BASE: &[u8] = br#"<Vehicle><Parts>
    <Part name="hull" class="Animated" mass="12" damageMax="8"/>
    </Parts></Vehicle>"#;
const WITH_PATCH: &[u8] = br#"<Vehicle><Parts>
    <Part name="hull" class="Animated" mass="12" damageMax="8"/>
    </Parts><Modifications><Modification name="Alternate"
    patchFile="Modifications/UnbuiltPatch.xml"/></Modifications></Vehicle>"#;

#[test]
fn missing_vehicle_implementation_is_marked_without_dropping_ships() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let folder = scratch.path();
    let archive = open_pair(folder, &missing_ship(), readable_entry(BASE), &[])?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&super::plan::LOCALES),
        None,
    )?;
    session.with_ships(CatalogRecordSelection::All, None, |snapshot| {
        check_unavailable_ship(&snapshot)
    })??;
    let loadouts = session.read_loadouts(CatalogRecordSelection::All, None)?;
    assert_eq!(
        loadouts.coverage.incomplete_fields,
        [0],
        "the SDK still reports incomplete port evidence"
    );

    let catalog = publish(folder, &archive)?;
    let [missing, readable] = ships(&catalog)? else {
        return Err("expected both physical Ship rows".into());
    };
    assert_eq!(missing.pointer("/recordIndex/value"), Some(&json!(0)));
    assert_eq!(readable.pointer("/recordIndex/value"), Some(&json!(1)));
    let absent = json!({"kind": "vehicleImplementation", "paths": MISSING_ALIASES});
    for field in ["mass", "massBasis", "hullHealth"] {
        assert_eq!(
            missing.get(field),
            Some(&json!({
                "state": "unreadable",
                "value": null,
                "containsEncryptedSource": null,
                "missingSource": absent,
            })),
            "{field} keeps its original state and the exhausted candidate paths"
        );
    }
    assert_eq!(
        missing.get("vehicleKind"),
        Some(&json!({
            "state": "present",
            "value": "spaceship",
            "containsEncryptedSource": null,
            "missingSource": absent,
        })),
        "the fallback kind remains visible with its source gap"
    );
    verify_clean_measurements(readable, false);
    assert_eq!(
        readable.get("vehicleKind"),
        Some(&json!({"state": "present", "value": "spaceship", "containsEncryptedSource": false})),
        "the readable sibling carries no missing-source member"
    );
    check_missing_implementation_loadouts(&catalog, &absent)
}

fn check_missing_implementation_loadouts(catalog: &Value, absent: &Value) -> TestResult {
    let [missing_loadout, readable_loadout] = loadouts_in_catalog(catalog)? else {
        return Err("expected both physical Loadout rows".into());
    };
    assert_eq!(
        missing_loadout.pointer("/sourceRecordIndex/value"),
        Some(&json!(0))
    );
    assert_eq!(
        readable_loadout.pointer("/sourceRecordIndex/value"),
        Some(&json!(1))
    );
    verify_marked_port_inventory(missing_loadout, absent, &["vehicle_implementation"]);
    assert!(readable_loadout.get("portInventoryMissingSource").is_none());
    assert_eq!(readable_loadout.get("issues"), Some(&json!([])));
    Ok(())
}

#[test]
fn missing_explicit_patch_marks_kind_and_preserves_proved_base_measurements() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let folder = scratch.path();
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(
            readable_ship("Alternate")
                .port(TestPort::new(PORT_NAME))
                .record(),
        )
        .build();
    let path = folder.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .entry(readable_entry(WITH_PATCH).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;

    let catalog = publish(folder, &archive)?;
    let [ship] = ships(&catalog)? else {
        return Err("expected one physical Ship row".into());
    };
    assert_eq!(
        ship.get("vehicleKind"),
        Some(&json!({
            "state": "present",
            "value": "spaceship",
            "containsEncryptedSource": true,
            "missingSource": {"kind": "vehiclePatch", "paths": [MISSING_PATCH]},
        })),
        "the affected field names the explicitly selected absent patch"
    );
    verify_clean_measurements(ship, true);
    let [loadout] = loadouts_in_catalog(&catalog)? else {
        return Err("expected one physical Loadout row".into());
    };
    verify_marked_port_inventory(
        loadout,
        &json!({"kind": "vehiclePatch", "paths": [MISSING_PATCH]}),
        &["vehicle_implementation"],
    );
    Ok(())
}

#[test]
fn verified_absence_does_not_admit_an_unreadable_sibling() -> TestResult {
    for existing in [
        readable_entry(b"<broken>"),
        readable_entry(BASE).encrypted(),
    ] {
        let scratch = tempfile::tempdir()?;
        let folder = scratch.path();
        let archive = open_pair(folder, &missing_ship(), existing, &[])?;
        assert_refused(folder, &archive, "the selected data is incomplete at ships")?;
    }
    Ok(())
}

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

fn assert_refused(folder: &Path, archive: &Archive, expected: &str) -> TestResult {
    let output = folder.join("catalog.json.zst");
    fs::write(&output, PRECEDING)?;
    let mut factory_called = false;
    let error = crate::write_basetool_catalog_file(
        archive,
        &BasetoolCatalogOptions::new(UNIX_EPOCH),
        folder,
        || {
            factory_called = true;
            CatalogFile::create(&output)
        },
    )
    .err()
    .ok_or("the independent source failure must refuse publication")?;
    assert_eq!(error.to_string(), expected);
    assert!(
        !factory_called,
        "the failed input never reaches publication"
    );
    assert_eq!(
        fs::read(output)?,
        PRECEDING,
        "the preceding catalog survives the refusal"
    );
    Ok(())
}

fn publish(folder: &Path, archive: &Archive) -> TestResult<Value> {
    let watch = ArchiveWatch::new(archive);
    let output = folder.join("catalog.json.zst");
    fs::write(&output, PRECEDING)?;
    let (_, file) = crate::write_basetool_catalog_file(
        archive,
        &BasetoolCatalogOptions::new(UNIX_EPOCH),
        folder,
        || CatalogFile::create(&output),
    )?;
    assert_eq!(
        fs::read(&output)?,
        PRECEDING,
        "the preceding catalog remains readable until commit"
    );
    file.commit_if_current(&watch)?;
    let payload = zstd::decode_all(File::open(output)?)?;
    let document: Value = serde_json::from_slice(&payload)?;
    let schema = super::super::schema::basetool_catalog_schema();
    jsonschema::validator_for(&schema)?
        .validate(&document)
        .map_err(|error| error.to_string())?;
    Ok(document)
}

fn ships(catalog: &Value) -> TestResult<&[Value]> {
    Ok(catalog
        .pointer("/catalog/ships")
        .and_then(Value::as_array)
        .ok_or("selected Ships")?)
}

fn loadouts_in_catalog(catalog: &Value) -> TestResult<&[Value]> {
    Ok(catalog
        .pointer("/catalog/loadouts")
        .and_then(Value::as_array)
        .ok_or("selected Loadouts")?)
}

fn verify_marked_port_inventory(loadout: &Value, missing_source: &Value, issues: &[&str]) {
    assert_eq!(
        loadout.get("portInventoryMissingSource"),
        Some(missing_source)
    );
    assert_eq!(loadout.get("issues"), Some(&json!(issues)));
    assert_eq!(
        loadout.pointer("/ports/0/name/value"),
        Some(&json!(PORT_NAME)),
        "the authored DataForge port remains visible"
    );
}

fn verify_clean_measurements(ship: &Value, encrypted: bool) {
    for (field, value) in [
        ("mass", json!(12.0)),
        ("massBasis", json!("parts")),
        ("hullHealth", json!(8.0)),
    ] {
        assert_eq!(
            ship.get(field),
            Some(
                &json!({"state": "present", "value": value, "containsEncryptedSource": encrypted})
            ),
            "{field} retains the independently proved measurement and marker"
        );
    }
}

fn open_pair(
    folder: &Path,
    missing: &TestEntity,
    existing: TestEntry,
    parts: &[TestEntity],
) -> TestResult<Archive> {
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(missing.record())
        .record(readable_ship("").record());
    for part in parts {
        database = database.record(part.record());
    }
    let input = folder.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(existing)
        .write_to(&input)?;
    Ok(Archive::open_with_key(input, None)?)
}

fn missing_ship() -> TestEntity {
    TestEntity::new(1, "FixtureShip", format!("{SHIP_PATH}.xml"))
        .vehicle(MISSING_IMPLEMENTATION, "")
        .port(TestPort::new(PORT_NAME))
}

fn ship_with_class_attachment() -> TestEntity {
    missing_ship().loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
        PORT_NAME,
        ATTACHMENT_CLASS,
    )]))
}

fn readable_ship(modification: &str) -> TestEntity {
    TestEntity::new(
        2,
        "FixtureReadable",
        "libs/foundry/records/entities/spaceships/FixtureReadable.xml",
    )
    .vehicle(READABLE_IMPLEMENTATION, modification)
}

fn readable_entry(xml: &'static [u8]) -> TestEntry {
    TestEntry::stored(format!("Data/{READABLE_IMPLEMENTATION}"), xml)
}

fn check_unavailable_ship(snapshot: &ShipSnapshot<'_>) -> TestResult {
    let [ship, _] = snapshot.rows() else {
        return Err("expected both physical Ship rows".into());
    };
    assert_eq!(ship.source().record_index().value(), Some(&0));
    assert_eq!(ship.source().record_path().value(), Some(&SHIP_PATH));
    assert_eq!(
        ship.vehicle_definition().value(),
        Some(&MISSING_IMPLEMENTATION),
        "the authored implementation selector remains readable"
    );
    for (field, state, origin) in [
        ("mass", ship.mass().state(), ship.mass().origin()),
        (
            "massBasis",
            ship.mass_basis().state(),
            ship.mass_basis().origin(),
        ),
        (
            "hullHealth",
            ship.hull_health().state(),
            ship.hull_health().origin(),
        ),
    ] {
        assert_eq!(state, SourceValueState::Unreadable, "{field}");
        assert!(!origin.source_set_complete(), "{field}");
    }
    let sources = snapshot.sources();
    assert_eq!(
        sources.coverage().incomplete_fields,
        [0],
        "the normal SDK query still reports incomplete vehicle evidence"
    );
    assert!(sources.dependency_coverage().directory_complete());
    assert!(!sources.dependency_coverage().is_complete());
    Ok(())
}
