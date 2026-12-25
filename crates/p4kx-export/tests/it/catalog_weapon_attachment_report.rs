// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogPublicationMode;
use p4kx_export::catalog_queries::equipment::with_weapon_sources;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::DataForgeEntry;
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestInstance, TestLoadout, TestLoadoutEntry, TestPort,
    TestStruct, TestType, TestValue, entity_schema,
};
use serde_json::{Value, json};

use super::{ROWS, catalog, proof};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::equipment::marker;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const SHARED_GUID: u128 = 2;
const UNKNOWN: &str = "grin_multitool_01_grapple";
const CLASS: &str = "Fixture_Module";

#[test]
fn unassessed_bindings_retain_ambiguous_and_unknown_attachment_selectors() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    parsed.with_weapon_sources(0, None, |checked| {
        parsed
            .values_only()
            .with_weapon_sources(0, None, |values| -> TestResult {
                let ([expected], [actual]) = (checked.rows(), values.rows.as_slice()) else {
                    return Err("one selected weapon".into());
                };
                crate::sdk_marker_values::check(&expected.ammo_bindings, &actual.ammo_bindings)
            })
    })??
}

#[test]
fn scoped_sources_keep_the_same_unplaced_attachments_as_the_full_catalog() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalogs = FixtureCatalogs::build(&archive, &entry, common::options())?;
    with_weapon_sources(&archive, 0, None, |snapshot| -> TestResult {
        let [owner] = snapshot.rows() else {
            return Err("one selected owner".into());
        };
        assert_marker_inventory(snapshot.source_inventory());
        marker::rows(&catalogs, ROWS, &owner.ammo_bindings)
    })?
}

#[test]
fn full_catalog_keeps_the_authored_targets_of_unplaced_attachments() -> TestResult {
    let mut document = catalog(
        &database(),
        DcbOrigin::Encrypted,
        CatalogPublicationMode::Normal,
    )?;
    let [binding] = proof::rows(&document, ROWS)? else {
        return Err("single physical declaration".into());
    };
    assert_eq!(binding.get("type"), Some(&json!("weaponMagazineSlots")));
    let slots = proof::at(binding, "/value")?;
    assert_eq!(slots.get("defaultAttachments"), Some(&json!([])));
    assert_eq!(slots.get("defaultAttachmentsComplete"), Some(&json!(false)));
    let [grapple, named, reference] = proof::rows(slots, "/unplacedAttachments")? else {
        return Err("only occupied entries are unplaced".into());
    };
    for (entry, port, class, reasons) in [
        (
            grapple,
            "grapple_attach",
            UNKNOWN,
            json!(["undeclaredPort", "unknownEntity"]),
        ),
        (named, "module_attach", CLASS, json!(["ambiguousEntity"])),
    ] {
        proof::present(entry, "portName", &json!(port), Some(true))?;
        proof::present(entry, "entityClassName", &json!(class), Some(true))?;
        assert_eq!(entry.get("entityClassReference"), Some(&Value::Null));
        assert_eq!(entry.get("reasons"), Some(&reasons));
    }
    proof::present(reference, "portName", &json!("canister_attach"), Some(true))?;
    proof::present(
        reference,
        "entityClassReference",
        &json!(common::guid(SHARED_GUID)),
        Some(true),
    )?;
    assert_eq!(reference.get("entityClassName"), Some(&Value::Null));
    assert_eq!(reference.get("reasons"), Some(&json!(["ambiguousEntity"])));
    proof::closure(&document)?;

    let validator = jsonschema::validator_for(&p4kx_export::catalog_schema())?;
    validator
        .validate(&document)
        .map_err(|error| error.to_string())?;
    let entries = document
        .pointer_mut(&format!("{ROWS}/0/value/unplacedAttachments"))
        .ok_or("report entries")?;
    *entries = json!([]);
    assert!(
        !validator.is_valid(&document),
        "incomplete coverage requires an explanation"
    );
    Ok(())
}

fn database() -> DataForgeBuilder {
    const COMPONENT: &str = "SCItemWeaponComponentParams";
    let item = |id, name: &str| {
        TestEntity::new(
            id,
            name,
            format!("libs/foundry/records/entities/scitem/ships/{name}_{id}.xml"),
        )
    };
    let owner = item(1, "Fixture_Tool")
        .attach_type("WeaponGun")
        .port(TestPort::new("magazine_attach"))
        .port(TestPort::new("module_attach"))
        .port(TestPort::new("canister_attach"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::class("grapple_attach", UNKNOWN),
            TestLoadoutEntry::empty("magazine_attach"),
            TestLoadoutEntry::class("module_attach", CLASS),
            TestLoadoutEntry::reference("canister_attach", SHARED_GUID),
        ]))
        .component(TestValue::Struct(TestInstance::new(COMPONENT)));
    entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(COMPONENT)
                .parent("DataForgeComponentParams")
                .field(
                    "ammoContainerRecord",
                    TestType::ReferenceTo("EntityClassDefinition".to_owned()),
                ),
        )
        .record(owner.record())
        .record(item(SHARED_GUID, "Fixture_First").record())
        .record(item(SHARED_GUID, "Fixture_Second").record())
        .record(item(4, "fixture_module").record())
        .record(item(5, CLASS).record())
}
