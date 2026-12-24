// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, OpenOptions, SourceValueState};
use p4kx_testkit::{
    self as kit, ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance,
    TestLoadout, TestLoadoutEntry, TestPort, TestRecord, TestStruct, TestType, TestValue,
};
use serde_json::{Value, json};

use super::super::loadout_query::read::WEAPON_INDEX_BUILDS;
use super::WeaponSource;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;

const WEAPON: &str = "SCItemWeaponComponentParams";
const CONTAINER: &str = "SAmmoContainerComponentParams";
const AMMO: u128 = 30;
const MAGAZINE: u128 = 20;
const PORT: &str = "magazine_attach";

fn invalid_pointer() -> TestValue {
    TestValue::Raw([u32::MAX.to_le_bytes(), 0_u32.to_le_bytes()].concat())
}

fn database(action: TestValue, extra_component: Option<TestValue>) -> DataForgeBuilder {
    let weapon = TestInstance::new(WEAPON)
        .value("fireActions", TestValue::Array(vec![action]))
        .value("ammoContainerRecord", TestValue::Reference(MAGAZINE));
    let owner = TestEntity::new(
        10,
        "Fixture_Gun",
        "libs/foundry/records/entities/scitem/ships/fixture_gun.xml",
    )
    .port(TestPort::new(PORT))
    .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
        PORT, MAGAZINE,
    )]))
    .component(TestValue::Struct(weapon));
    let mut magazine = TestEntity::new(
        MAGAZINE,
        "Fixture_Magazine",
        "libs/foundry/records/entities/scitem/ships/fixture_magazine.xml",
    )
    .component(TestValue::Struct(
        TestInstance::new(CONTAINER).value("ammoParamsRecord", TestValue::Reference(AMMO)),
    ));
    if let Some(component) = extra_component {
        magazine = magazine.component(component);
    }
    kit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(TestStruct::new("SWeaponActionParams"))
        .structure(TestStruct::new("AmmoParams"))
        .structure(
            TestStruct::new(WEAPON)
                .parent("DataForgeComponentParams")
                .array(
                    "fireActions",
                    TestType::StrongPointer("SWeaponActionParams".into()),
                )
                .field(
                    "ammoContainerRecord",
                    TestType::ReferenceTo("EntityClassDefinition".into()),
                ),
        )
        .structure(
            TestStruct::new(CONTAINER)
                .parent("DataForgeComponentParams")
                .field(
                    "ammoParamsRecord",
                    TestType::ReferenceTo("AmmoParams".into()),
                ),
        )
        .record(owner.record())
        .record(magazine.record())
        .record(TestRecord::new(
            AMMO,
            "AmmoParams",
            "AmmoParams.Fixture",
            "fixture/ammo.xml",
        ))
}

#[derive(Clone, Copy)]
enum Directory {
    Complete,
    Recovered,
}

fn archive(
    db: &DataForgeBuilder,
    directory: Directory,
) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let mut bytes = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", db.build()))
        .entry(TestEntry::stored("Data/unrelated.xml", "<unused/>"))
        .build();
    let recover = matches!(directory, Directory::Recovered);
    if recover {
        crate::damaged_archive::remove_directory_record_and_end(&mut bytes)?;
    }
    std::fs::write(&path, bytes)?;
    Ok((
        folder,
        Archive::open_with(path, OpenOptions::new().recover(recover))?,
    ))
}

#[test]
fn values_preserve_mounted_magazines_without_optional_field_observations() -> TestResult {
    let (_folder, archive) = archive(&database(TestValue::Null, None), Directory::Complete)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_weapon_sources(0, None, |view| -> TestResult {
            let [row] = view.rows.as_slice() else {
                return Err("one weapon owner".into());
            };
            let bindings = serde_json::to_value(&row.ammo_bindings)?;
            let mount = bindings
                .pointer("/0/value/defaultAttachments/0")
                .ok_or("mounted magazine")?;
            assert_eq!(
                mount
                    .pointer("/magazineRecordIndex/value")
                    .and_then(Value::as_u64),
                Some(1),
                "magazine index"
            );
            assert_eq!(
                mount
                    .pointer("/ammoRecordIndex/value")
                    .and_then(Value::as_u64),
                Some(2),
                "ammunition index"
            );
            assert!(
                bindings
                    .pointer("/0/value/defaultAttachmentsComplete")
                    .is_none(),
                "no completeness claim"
            );
            assert_eq!(
                OriginalValueFact::observation_count(),
                before,
                "no optional observations"
            );
            parsed.with_weapon_sources(0, None, |checked| -> TestResult {
                let [expected] = checked.rows() else {
                    return Err("one checked weapon owner".into());
                };
                markers::check(&expected.ammo_bindings, &row.ammo_bindings)
            })?
        })??;
    assert!(
        OriginalValueFact::observation_count() > before,
        "checked observations"
    );
    Ok(())
}

#[test]
fn a_failed_action_is_still_observed_by_the_values_visitor() -> TestResult {
    let (_folder, archive) = archive(&database(invalid_pointer(), None), Directory::Complete)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let before = OriginalValueFact::observation_count();
    let summary = parsed.values_only().visit_weapon_sources(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |_, view| -> TestResult {
            let [row] = view.rows.as_slice() else {
                return Err("one owner".into());
            };
            let weapon = row.weapon_actions.first().ok_or("weapon")?;
            let slot = weapon
                .fire_actions()
                .value()
                .and_then(|actions| actions.first())
                .ok_or("slot")?;
            assert!(
                matches!(slot.state(), SourceValueState::Unreadable),
                "failed action state"
            );
            Ok(())
        },
    )?;
    assert_eq!(summary.owner_count, 1, "readable owner");
    assert!(
        OriginalValueFact::observation_count() > before,
        "failed action attempt"
    );
    Ok(())
}

fn ammo_bindings(rows: &[WeaponSource<'_>]) -> TestResult<Value> {
    let [owner] = rows else {
        return Err("one weapon owner".into());
    };
    Ok(serde_json::to_value(&owner.ammo_bindings)?)
}

fn weapon_bindings(db: &DataForgeBuilder, directory: Directory) -> TestResult<(Value, Value)> {
    let (_folder, archive) = archive(db, directory)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let checked = parsed.with_weapon_sources(0, None, |view| ammo_bindings(view.rows()))??;
    let values = parsed
        .values_only()
        .with_weapon_sources(0, None, |view| ammo_bindings(&view.rows))??;
    Ok((checked, values))
}

#[test]
fn an_unreadable_component_can_hide_another_magazine_container() -> TestResult {
    let db = database(TestValue::Null, Some(invalid_pointer()));
    let (checked, values) = weapon_bindings(&db, Directory::Complete)?;
    for bindings in [&checked, &values] {
        assert_eq!(
            bindings.pointer("/0/value/defaultAttachments"),
            Some(&json!([])),
            "a unique mounted container cannot be established"
        );
        let unplaced = bindings
            .pointer("/0/value/unplacedAttachments")
            .and_then(Value::as_array)
            .ok_or("unplaced attachments")?;
        let [failure] = unplaced.as_slice() else {
            return Err("one observed placement failure".into());
        };
        assert_eq!(
            failure.pointer("/portName/value"),
            Some(&json!(PORT)),
            "observed port"
        );
        assert_eq!(
            failure.get("reasons"),
            Some(&json!(["unreadable"])),
            "unknown component target"
        );
    }
    Ok(())
}

#[test]
fn directory_damage_adds_only_a_checked_coverage_warning() -> TestResult {
    let db = database(TestValue::Null, None);
    let (checked, values) = weapon_bindings(&db, Directory::Recovered)?;
    for bindings in [&checked, &values] {
        assert_eq!(
            bindings.pointer("/0/value/defaultAttachments/0/magazineRecordIndex/value"),
            Some(&json!(1)),
            "the readable mount survives directory recovery"
        );
    }
    let complete = "/0/value/defaultAttachmentsComplete";
    let unplaced = "/0/value/unplacedAttachments";
    assert_eq!(
        checked.pointer(complete),
        Some(&json!(false)),
        "incomplete directory"
    );
    assert_eq!(
        checked.pointer(unplaced),
        Some(&json!([{
            "portName": null,
            "entityClassName": null,
            "entityClassReference": null,
            "reasons": ["unreadable"]
        }])),
        "no particular target accounts for the missing coverage"
    );
    assert!(values.pointer(complete).is_none(), "unassessed coverage");
    assert_eq!(
        values.pointer(unplaced),
        Some(&json!([])),
        "no observed failures"
    );
    Ok(())
}

#[test]
fn weapon_visitors_build_the_class_index_once_and_only_on_demand() -> TestResult {
    let db = database(TestValue::Null, None).record(
        TestRecord::new(
            40,
            "EntityClassDefinition",
            "EntityClassDefinition.Fixture_Gun_Alias",
            "libs/foundry/records/entities/scitem/ships/fixture_gun_alias.xml",
        )
        .with_instance_index(0),
    );
    let (_folder, archive) = archive(&db, Directory::Complete)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let before = WEAPON_INDEX_BUILDS.get();
    let rows = parsed
        .values_only()
        .with_weapon_sources(1, None, |view| view.rows.len())?;
    assert_eq!(rows, 1, "the magazine has no ports");
    assert_eq!(WEAPON_INDEX_BUILDS.get(), before, "no loadout requested");
    let mut owners = Vec::new();
    let checked = parsed.visit_weapon_sources(
        CatalogRecordSelection::All,
        None,
        |index, view| -> TestResult {
            owners.push((index, view.rows().len()));
            Ok(())
        },
    )?;
    assert_eq!(owners, [(0, 1), (1, 1), (3, 1)], "two guns and a magazine");
    assert_eq!(WEAPON_INDEX_BUILDS.get(), before + 1, "checked visitor");
    let mut visited = Vec::new();
    let values = parsed.values_only().visit_weapon_sources(
        CatalogRecordSelection::All,
        None,
        |index, view| -> TestResult {
            visited.push((index, view.rows.len()));
            Ok(())
        },
    )?;
    assert_eq!(visited, owners, "the same physical owners and row counts");
    assert_eq!(values.owner_count, checked.owner_count(), "visitor totals");
    assert_eq!(WEAPON_INDEX_BUILDS.get(), before + 2, "values visitor");
    Ok(())
}
