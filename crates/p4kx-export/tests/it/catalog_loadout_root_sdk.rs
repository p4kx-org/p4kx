// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::equipment::LoadoutOwnerKind;
use p4kx_export::catalog_queries::{CatalogQuerySession, CatalogRecordSelection};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestPort, TestRecord, TestStruct, entity_schema};
use serde_json::{Value, json};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;

const ITEM_GUID: u128 = 0xf0;
const SHIP_GUID: u128 = 0x10;

#[test]
fn loadout_root_identity_survives_item_staging_and_matches_the_sdk() -> TestResult {
    let database = root_database();
    for (origin, encrypted) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&database, origin)?;
        let catalog: Value = serde_json::from_slice(
            build_catalog(&archive, common::options().with_full_provenance())?.json(),
        )?;
        let selected = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?
            .read_loadouts(CatalogRecordSelection::All, None)?;
        assert_marker_inventory(&selected.source_inventory);
        let [ship, item] = selected.rows.as_slice() else {
            return Err("one retained Ship and one staged Item".into());
        };
        assert!(matches!(ship.entity_kind(), LoadoutOwnerKind::Ship));
        assert!(matches!(item.entity_kind(), LoadoutOwnerKind::Item));
        assert_eq!(ship.record_index(), 1);
        assert_eq!(item.record_index(), 0);
        assert_eq!(selected.coverage.skipped_leftovers, 1);
        let port = item.port(&[0]).ok_or("the selected Item port")?;
        assert_eq!(port.display_name_key(), None);
        assert_eq!(
            port.source_display_name_key().value().map(String::as_str),
            Some("@LOC_EMPTY"),
            "the typed getter retains the authored placeholder",
        );
        for row in &selected.rows {
            let index = row.source_record_index();
            let guid = row.source_entity_guid();
            let kind = row.source_entity_kind();
            assert_eq!(index.value(), Some(&row.record_index()));
            assert_eq!(guid.value(), Some(&row.entity_guid()));
            assert_eq!(kind.value(), Some(&row.entity_kind()));
            for marker in [index.origin(), guid.origin(), kind.origin()] {
                assert_eq!(marker.contains_encrypted_source(), Some(encrypted));
            }
        }
        assert_projected_rows(&catalog, &selected.rows)?;
        verify_identity(&catalog, encrypted)?;
        verify_port_attributes(&catalog, encrypted)?;
    }
    Ok(())
}

#[test]
fn loadout_owner_kind_retains_the_known_absent_name_selector() -> TestResult {
    let database = entity_schema(DataForgeBuilder::new()).record(
        TestEntity::new(
            SHIP_GUID,
            "FixtureUnnamed",
            "libs/foundry/records/entities/groundvehicles/fixture/owner",
        )
        .record()
        .without_name(),
    );
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let output: Value = serde_json::from_slice(
        build_catalog(&archive, common::options().with_full_provenance())?.json(),
    )?;
    let selected = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?
        .read_loadouts(CatalogRecordSelection::RecordIndex(0), None)?;
    assert_marker_inventory(&selected.source_inventory);
    assert_eq!(selected.coverage.skipped_leftovers, 0);
    assert_projected_rows(&output, &selected.rows)?;
    let [row] = proof::rows(&output, "/loadouts")? else {
        return Err("the admitted original owner with no stored name".into());
    };
    verify_row(&output, row, 0, SHIP_GUID, "ship", false)?;
    proof::closure(&output)
}

fn assert_projected_rows(
    catalog: &Value,
    rows: &[p4kx_export::catalog_queries::equipment::Loadout],
) -> TestResult {
    let mut expected = proof::at(catalog, "/loadouts")?.clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        serde_json::to_value(rows)?,
        expected,
        "the Item spool preserves typed owner values and markers"
    );
    Ok(())
}

fn verify_identity(output: &Value, encrypted: bool) -> TestResult {
    let [ship, item] = proof::rows(output, "/loadouts")? else {
        return Err("exactly two physical original Loadout rows".into());
    };
    verify_row(output, ship, 1, SHIP_GUID, "ship", encrypted)?;
    verify_row(output, item, 0, ITEM_GUID, "item", encrypted)?;
    proof::closure(output)
}

fn verify_port_attributes(output: &Value, encrypted: bool) -> TestResult {
    let port = proof::at(output, "/loadouts/1/ports/0")?;
    proof::present(
        port,
        "displayNameKey",
        &json!("@LOC_EMPTY"),
        Some(encrypted),
    )?;
    let mut locations = std::collections::BTreeSet::new();
    for (field, expected) in [
        ("minSize", json!(0)),
        ("maxSize", json!(3)),
        ("flags", json!(["visible", "uneditable", "visible"])),
        ("portTags", json!(["$Offer", "Other", "$Offer"])),
        ("requiredTags", json!([])),
    ] {
        let cell = proof::present(port, field, &expected, Some(encrypted))?;
        let original = proof::uses(output, cell)?;
        let [datum] = original
            .into_iter()
            .filter(|usage| usage.get("role").and_then(Value::as_str) == Some("conversion"))
            .collect::<Vec<_>>()[..]
        else {
            return Err(format!("exactly one original {field} conversion").into());
        };
        assert_eq!(
            proof::at(datum, "/location/indices/0")?,
            "0",
            "{field} belongs to the physical Item Record",
        );
        assert!(
            locations.insert(proof::at(datum, "/location")?.to_string()),
            "{field} retains its own original slot",
        );
    }
    Ok(())
}

fn verify_row(
    output: &Value,
    row: &Value,
    index: u32,
    guid: u128,
    kind: &str,
    encrypted: bool,
) -> TestResult {
    let index_cell = proof::present(row, "sourceRecordIndex", &json!(index), Some(encrypted))?;
    let guid_cell = proof::present(
        row,
        "entityGuid",
        &json!(common::guid(guid)),
        Some(encrypted),
    )?;
    let kind_cell = proof::present(row, "entityKind", &json!(kind), Some(encrypted))?;
    let coordinate = index.to_string();
    verify_uses(
        output,
        index_cell,
        &coordinate,
        &[("recordIndex", "selector")],
    )?;
    verify_uses(output, guid_cell, &coordinate, &[("guid", "payload")])?;
    verify_uses(
        output,
        kind_cell,
        &coordinate,
        &[
            ("fileName", "conversion"),
            ("fileName", "selector"),
            ("recordName", "selector"),
            ("sourceType", "selector"),
        ],
    )
}

fn verify_uses(output: &Value, cell: &Value, index: &str, expected: &[(&str, &str)]) -> TestResult {
    let uses = proof::uses(output, cell)?;
    let mut actual = Vec::with_capacity(uses.len());
    for usage in uses {
        assert_eq!(
            proof::at(usage, "/location/namespace")?,
            "dataforgeRecordHeader",
            "original DataForge header namespace"
        );
        assert_eq!(
            proof::at(usage, "/location/indices/0")?,
            index,
            "physical record index"
        );
        let field = proof::at(usage, "/location/field")?
            .as_str()
            .ok_or("original header field")?;
        let role = proof::at(usage, "/role")?
            .as_str()
            .ok_or("original source use role")?;
        actual.push((field, role));
    }
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "only the field's actual original header inputs"
    );
    Ok(())
}

fn root_database() -> DataForgeBuilder {
    entity_schema(DataForgeBuilder::new())
        .record(
            TestEntity::new(
                ITEM_GUID,
                "FixtureLoadoutItem",
                "libs/foundry/records/entities/scitem/fixture/root_item.xml",
            )
            .port(
                TestPort::new("fixture_port")
                    .sizes(0, 3)
                    .flags("$visible uneditable $visible")
                    .tags("$Offer Other $Offer", ""),
            )
            .record(),
        )
        .record(
            TestEntity::new(
                SHIP_GUID,
                "FixtureContestant",
                r"LIBS\Foundry/Records\Entities/SPACESHIPS/fixture/root_ship.XML",
            )
            .record(),
        )
        .record(
            TestEntity::new(
                0x30,
                "Fixture_LOADOUT_TEST",
                "libs/foundry/records/entities/scitem/fixture/with_ports.xml",
            )
            .port(TestPort::new("fixture_port"))
            .record(),
        )
        .record(
            TestEntity::new(
                0x40,
                "FixtureItemWithoutPorts",
                "libs/foundry/records/entities/legacyitems/fixture/no_ports.xml",
            )
            .record(),
        )
        .structure(TestStruct::new("entityclassdefinition"))
        .record(TestRecord::new(
            0x50,
            "entityclassdefinition",
            "entityclassdefinition.FixtureWrongType",
            "libs/foundry/records/entities/spaceships/fixture/wrong_type.xml",
        ))
}
