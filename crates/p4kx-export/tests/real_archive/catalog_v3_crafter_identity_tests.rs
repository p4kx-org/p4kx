// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_extraction::DataForge;
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};
use serde_json::{Value, json};

use super::{TestResult, check_catalog_identities, check_unique_guids, definition_identity, list};
use crate::commodity_v3_fixture as fixture;
use crate::commodity_v3_fixture_records::{composition, container, entity, resource};
use crate::commodity_v3_fixture_schema;

const ALIAS: u128 = 0x105;
const DUAL: u128 = 0x106;
const COMPONENT: &str = "CrafterComponentParams";

fn component() -> TestValue {
    TestValue::Struct(
        TestInstance::new(COMPONENT)
            .value("maxJobsInHistory", TestValue::Int32(1))
            .value("baseCraftingTime", TestValue::Single(1.0)),
    )
}

fn station(name: &str) -> TestRecord {
    TestRecord::new(
        ALIAS,
        "EntityClassDefinition",
        format!("EntityClassDefinition.{name}"),
        format!("libs/foundry/records/entities/basebuilding/interactables/{name}.xml"),
    )
    .value("Components", TestValue::Array(vec![component()]))
    .value("StaticEntityClassData", TestValue::Array(Vec::new()))
}

fn database() -> DataForgeBuilder {
    let fallback = fixture::RESOURCE_FALLBACK;
    commodity_v3_fixture_schema::database()
        .structure(
            TestStruct::new(COMPONENT)
                .parent("FixtureComponent")
                .field("maxJobsInHistory", TestType::Int32)
                .field("baseCraftingTime", TestType::Single),
        )
        .record(resource(fallback, "Fallback", "@fallback_resource_name"))
        .record(entity(
            DUAL,
            "ResourceCrafter",
            vec![component(), container(vec![composition(Some(fallback))])],
            Vec::new(),
        ))
        .record(station("First"))
        .record(station("Second"))
}

#[test]
fn crafter_aliases_retain_physical_order_and_other_roles() -> TestResult {
    let database = database();
    let (built, mut catalog) = fixture::build(&database)?;
    check_catalog_identities(&catalog, built.summary(), &[(Kind::Crafters, 3)])?;
    let bytes = database.build();
    let forge = DataForge::open(&bytes)?;
    definition_identity::check_original_crafters(&catalog, &forge)?;

    let guids = list(&catalog, Kind::Crafters)?
        .iter()
        .map(|row| crate::catalog_v3_consumer::identity(row, Kind::Crafters))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        guids,
        [
            fixture::guid(ALIAS),
            fixture::guid(ALIAS),
            fixture::guid(DUAL)
        ],
        "two physical aliases and one dual-role Entity"
    );
    let dual = fixture::guid(DUAL);
    assert!(
        list(&catalog, Kind::Commodities)?
            .iter()
            .any(|row| row.pointer("/guid/value").and_then(Value::as_str) == Some(dual.as_str())),
        "the dual-role Entity also appears among commodities"
    );

    *catalog
        .pointer_mut("/definitions/crafters/rows/0/recordPath/value")
        .ok_or("original station path")? = json!("different.xml");
    check_unique_guids(&catalog)?;
    assert!(
        definition_identity::check_original_crafters(&catalog, &forge).is_err(),
        "the physical owner must match its original header"
    );
    Ok(())
}

#[test]
fn crafter_identity_rejects_disorder_duplicate_indices_and_wrong_types() -> TestResult {
    let (_, mut catalog) = fixture::build(&database())?;
    check_unique_guids(&catalog)?;
    assert_eq!(
        list(&catalog, Kind::Crafters)?.len(),
        3,
        "complete Crafter fixture"
    );
    for other in [1, 2] {
        swap(&mut catalog, other)?;
        assert!(
            check_unique_guids(&catalog).is_err(),
            "out-of-order Crafter pair 0 and {other}"
        );
        swap(&mut catalog, other)?;
    }
    let first = catalog
        .pointer("/definitions/crafters/rows/0/recordIndex/value")
        .and_then(Value::as_u64)
        .ok_or("first station index")?;
    for (field, invalid) in [
        (
            "/definitions/crafters/rows/2/recordIndex/value",
            json!(first),
        ),
        (
            "/definitions/crafters/rows/0/sourceType/value",
            json!("ResourceType"),
        ),
    ] {
        let original =
            std::mem::replace(catalog.pointer_mut(field).ok_or("Crafter field")?, invalid);
        assert!(
            check_unique_guids(&catalog).is_err(),
            "invalid identity at {field}"
        );
        *catalog.pointer_mut(field).ok_or("Crafter field")? = original;
    }
    check_unique_guids(&catalog)
}

fn swap(catalog: &mut Value, other: usize) -> TestResult {
    catalog
        .pointer_mut("/definitions/crafters/rows")
        .and_then(Value::as_array_mut)
        .ok_or("Crafter rows")?
        .swap(0, other);
    Ok(())
}
