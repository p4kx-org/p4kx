// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntity, TestEntry, TestInstance,
    TestLoadout, TestLoadoutEntry, TestPort, TestValue,
};
use serde_json::{Value, json};

use super::{TestResult, loadouts_in_catalog, publish, readable_entry, readable_ship};

const VEHICLE: &[u8] = br#"<Vehicle><Parts>
    <Part name="hull" class="Animated" mass="12" damageMax="8"><Parts>
        <Part name="mount" class="ItemPort"><ItemPort flags="$uneditable"/></Part>
        <Part name="spare" class="ItemPort">
            <ItemPort minSize="1" maxSize="2" display_name="@fixture_spare"/>
        </Part>
    </Parts></Part>
</Parts></Vehicle>"#;
const SLOT: &str = "@port_NameMissileRackSlot01";

fn reduced_document() -> TestResult<Value> {
    let scratch = tempfile::tempdir()?;
    let input = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()))
        .entry(readable_entry(VEHICLE))
        .entry(localization(Language::English, r"Rack\nslot", "Spare"))
        .entry(localization(Language::German, "Steckplatz", "Reserve").encrypted())
        .write_to(&input)?;
    let archive = Archive::open_with_key(input, Some(p4kx_testkit::test_key()))?;
    publish(scratch.path(), &archive)
}

#[test]
fn empty_item_ports_keep_visibility_and_flag_diagnostics_at_every_depth() -> TestResult {
    let document = reduced_document()?;
    let [ship, rack, standalone] = loadouts_in_catalog(&document)? else {
        return Err("expected the ship, its rack and a standalone item".into());
    };
    let mount = &ship["ports"][0];
    assert_eq!(mount["visibility"]["value"], "visible", "vehicle XML wins");
    assert_eq!(
        mount["mountFlags"]["value"],
        json!({
            "editability": "editable", "swapOnly": false, "unknownWords": []
        }),
        "the Record supplies the effective flags"
    );
    for slot in [
        &ship["ports"][0]["ports"][0],
        &rack["ports"][0],
        &standalone["ports"][0],
    ] {
        assert_eq!(slot["itemGuid"]["value"], Value::Null);
        assert_eq!(
            slot["flags"]["value"],
            json!([
                "invisible",
                "eneditable",
                "£editable",
                "4uneditable",
                "£uneditable",
                "other",
                "other"
            ])
        );
        assert_eq!(
            slot["visibility"],
            json!({
                "state": "present", "value": "invisible", "containsEncryptedSource": null
            })
        );
        assert_eq!(
            slot["mountFlags"],
            json!({
                "state": "present", "containsEncryptedSource": false,
                "value": {"editability": "presentUnmarked", "swapOnly": false, "unknownWords": [
                    {"word": "eneditable", "suggestedEditability": "editable"},
                    {"word": "£editable", "suggestedEditability": "editable"},
                    {"word": "4uneditable", "suggestedEditability": "uneditable"},
                    {"word": "£uneditable", "suggestedEditability": "uneditable"},
                    {"word": "other", "suggestedEditability": null},
                    {"word": "other", "suggestedEditability": null}
                ]}
            })
        );
    }
    Ok(())
}

#[test]
fn reduced_loadout_labels_cover_vehicle_and_item_ports_in_both_languages() -> TestResult {
    let document = reduced_document()?;
    let [ship, rack, standalone] = loadouts_in_catalog(&document)? else {
        return Err("expected the ship, its rack and a standalone item".into());
    };
    assert_eq!(ship["entityKind"]["value"], "ship");
    assert_eq!(rack["entityKind"]["value"], "item");
    assert_eq!(ship["ports"][0]["displayNameKey"]["value"], "@LOC_EMPTY");
    assert_eq!(
        ship["ports"][0]["ports"][0]["displayNameKey"]["value"],
        SLOT
    );
    assert_eq!(rack["ports"][0]["displayNameKey"]["value"], SLOT);
    assert_eq!(
        ship["ports"][1]["displayNameKey"]["value"],
        "@fixture_spare"
    );
    assert_eq!(
        standalone["ports"][0]["displayNameKey"]["value"],
        "@fixture_partial"
    );

    let rows = document["catalog"]["texts"]["gameTexts"]
        .as_array()
        .ok_or("protected texts")?;
    assert_eq!(rows.len(), 3, "deduplicated, no unused or placeholder keys");
    let label = |key: &str| rows.iter().find(|row| row["key"]["value"] == key);
    let slot = label(SLOT).ok_or("rack slot label")?;
    assert_eq!(slot["id"]["value"], format!("text:{}:{SLOT}", SLOT.len()));
    assert_eq!(slot["key"]["containsEncryptedSource"], false);
    assert_eq!(slot["translations"]["containsEncryptedSource"], true);
    let forms = &slot["translations"]["value"];
    assert_eq!(forms["en"]["sourceText"]["value"], r"Rack\nslot");
    assert_eq!(forms["en"]["displayText"]["value"], "Rack\nslot");
    assert_eq!(forms["en"]["displayText"]["containsEncryptedSource"], false);
    assert_eq!(forms["de"]["displayText"]["value"], "Steckplatz");
    assert_eq!(forms["de"]["displayText"]["containsEncryptedSource"], true);
    let spare = label("@fixture_spare").ok_or("vehicle-only label")?;
    assert_eq!(
        spare["translations"]["value"]["de"]["displayText"]["value"],
        "Reserve"
    );
    let partial = label("@fixture_partial").ok_or("item-only label")?;
    assert_eq!(
        partial["translations"]["value"]["de"]["sourceText"]["state"],
        "absent"
    );
    Ok(())
}

fn localization(language: Language, slot: &str, spare: &str) -> TestEntry {
    let mut ini = GlobalIniBuilder::new()
        .text("port_NameMissileRackSlot01", slot)
        .text("fixture_spare", spare)
        .text("unselected", "Unselected");
    if language == Language::English {
        ini = ini.text("fixture_partial", "Partial");
    }
    TestEntry::stored(language.global_ini_path(), ini.build())
}

fn database() -> Vec<u8> {
    let ship = readable_ship("")
        .port(TestPort::new("mount").flags("$Invisible Editable"))
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
            "mount", 3,
        )]));
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(ship.record())
        .record(rack(3, "FixtureRack", SLOT).record())
        .record(rack(4, "FixtureStandalone", "@fixture_partial").record())
        .build()
}

fn rack(guid: u128, class: &str, key: &str) -> TestEntity {
    let port = TestInstance::new("SItemPortDef")
        .value("Name", TestValue::text("slot"))
        .value(
            "Flags",
            TestValue::text("$invisible eneditable £editable 4uneditable £uneditable other other"),
        )
        .value("DisplayName", TestValue::text(key));
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/scitem/fixture/{class}.xml"),
    )
    .attach_type("MissileRack")
    .component(TestValue::Struct(
        TestInstance::new("SItemPortContainerComponentParams")
            .value("Ports", TestValue::Array(vec![TestValue::Struct(port)])),
    ))
}
