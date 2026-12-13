// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, CryXmlByteOrder, CryXmlSignature, DataForgeBuilder, TestElement, TestEntry,
    TestRecord, TestStruct, TestType, TestValue, test_key,
};
use serde_json::json;

use crate::StarmapTraversalBudget;
use crate::build::original_input::test_support::TestResult;
use crate::shops::REGISTRY;

const OBJECT: u128 = 0x1207_0001;
const ENTITY: &str = "12070000-0000-4000-8000-000000000001";
const SHOP: &str = "Data/ObjectContainers/PU/Shops/food/cafe/hall.socpak";
const SYSTEM: &str = "Data/ObjectContainers/PU/system/fixture/fixturesystem.socpak";

#[test]
fn explicit_clear_shop_inputs_certify_class_and_placed_name() -> TestResult {
    Fixture::new(Member::Declared).check(Some(false), Some(false), Some(false))
}

#[test]
fn malformed_declarations_only_affect_the_fields_they_supply() -> TestResult {
    Fixture::new(Member::Malformed).check(None, Some(false), None)
}

#[test]
fn encrypted_registry_and_ancestors_dominate_unknown_shop_inputs() -> TestResult {
    let mut registry = Fixture::new(Member::Malformed);
    registry.registry = registry.registry.encrypted();
    registry.check(Some(true), Some(true), Some(true))?;

    let mut container = Fixture::new(Member::Malformed);
    container.shop = container.shop.encrypted();
    container.check(Some(true), Some(false), None)?;

    let mut placement = Fixture::new(Member::Malformed);
    placement.system = placement.system.encrypted();
    placement.check(None, Some(false), Some(true))?;

    let mut names = Fixture::new(Member::Malformed);
    names.database = names.database.encrypted();
    names.check(None, Some(true), Some(true))
}

#[test]
fn lossy_registry_retains_shop_values_but_cannot_certify_plain_origins() -> TestResult {
    for expected in [None, Some(true)] {
        let mut fixture = Fixture::new(Member::Declared);
        let mut bytes = registry();
        let label = b"FixtureLabel";
        let offset = bytes
            .windows(label.len())
            .position(|text| text == label)
            .ok_or("shop label")?;
        *bytes.get_mut(offset).ok_or("label start")? = 0xff;
        let entry = TestEntry::stored(REGISTRY, bytes);
        fixture.registry = if expected.is_some() {
            entry.encrypted()
        } else {
            entry
        };
        let scratch = tempfile::tempdir()?;
        let archive = fixture.open(scratch.path())?;
        let summary = super::visit_shops(&archive, StarmapTraversalBudget::new(), None, |shop| {
            assert_eq!(shop.kind.value().map(String::as_str), Some("food"));
            assert_eq!(shop.brand.value().map(String::as_str), Some("cafe"));
            for origin in [
                shop.kind.origin(),
                shop.brand.origin(),
                shop.starmap_object_guid.origin(),
            ] {
                assert!(
                    !origin.source_set_complete(),
                    "the registry required text repair"
                );
                assert_eq!(origin.contains_encrypted_source(), expected);
            }
            Ok::<_, super::ReducedError>(())
        })?;
        assert_eq!(summary.row_count, 2);
        assert!(
            !summary.coverage.registry_complete,
            "the lossy registry is incomplete"
        );
        assert!(
            matches!(
                super::read_shops(&archive, scratch.path(), None),
                Err(super::ReducedError::IncompleteScope("shops"))
            ),
            "the reduced catalog still rejects an incomplete registry"
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Member {
    Declared,
    Malformed,
}

impl Member {
    fn container(self, name: &str, body: String) -> Vec<u8> {
        let entry = TestEntry::stored(name, body);
        let entry = match self {
            Self::Declared => entry.with_encryption_field(0),
            Self::Malformed => entry.with_encryption_block([0, 0, 9, 9]),
        };
        ArchiveBuilder::new().entry(entry).build()
    }
}

struct Fixture {
    registry: TestEntry,
    database: TestEntry,
    shop: TestEntry,
    system: TestEntry,
}

impl Fixture {
    fn new(member: Member) -> Self {
        let database = DataForgeBuilder::new()
            .version(8)
            .structure(TestStruct::new("StarMapObject").field("name", TestType::String))
            .record(
                TestRecord::new(
                    OBJECT,
                    "StarMapObject",
                    "StarMapObject.Hall",
                    "libs/foundry/records/starmap/pu/system/fixture/hall.xml",
                )
                .value("name", TestValue::text("@fixture_hall")),
            )
            .build();
        let metadata =
            format!(r#"<EntityComponentShop><Entity CryGUID="{ENTITY}"/></EntityComponentShop>"#);
        let system = format!(
            r#"<ObjectContainer><ChildObjectContainers>
            <Child pos="1,2,3" entityName="Alias" starMapRecord="00000000-0000-0000-0000-{OBJECT:012x}"/>
            </ChildObjectContainers></ObjectContainer>"#
        );
        Self {
            registry: TestEntry::stored(REGISTRY, registry()),
            database: TestEntry::stored("Data/Game2.dcb", database),
            shop: TestEntry::stored(
                SHOP,
                member.container("metadata/entitycomponentshop.xml", metadata),
            ),
            system: TestEntry::stored(SYSTEM, member.container("fixturesystem.xml", system)),
        }
    }

    fn open(self, folder: &Path) -> TestResult<Archive> {
        let path = folder.join("Data.p4k");
        ArchiveBuilder::v2()
            .entry(self.registry)
            .entry(self.database)
            .entry(self.shop)
            .entry(self.system)
            .write_to(&path)?;
        Ok(Archive::open_with_key(path, Some(test_key()))?)
    }

    fn check(
        self,
        classification: Option<bool>,
        class_link: Option<bool>,
        placed_link: Option<bool>,
    ) -> TestResult {
        let scratch = tempfile::tempdir()?;
        let archive = self.open(scratch.path())?;
        let (shops, _) = super::read_shops(&archive, scratch.path(), None)?;
        let rows = serde_json::to_value(shops)?;
        let Some([by_class, by_entity]) = rows.as_array().map(Vec::as_slice) else {
            return Err("both physical registry placements must survive".into());
        };
        let guid = format!("00000000-0000-0000-0000-{OBJECT:012x}");
        for (row, location, link) in [
            (by_class, "Hall", class_link),
            (by_entity, "Alias", placed_link),
        ] {
            assert_eq!(row.pointer("/location/value"), Some(&json!(location)));
            for (field, value, marker) in [
                ("kind", "food", classification),
                ("brand", "cafe", classification),
                ("starmapObjectGuid", guid.as_str(), link),
            ] {
                assert_eq!(
                    row.get(field),
                    Some(
                        &json!({"state": "present", "value": value, "containsEncryptedSource": marker})
                    ),
                    "{location} via {field}"
                );
            }
        }
        Ok(())
    }
}

fn registry() -> Vec<u8> {
    let root = "12070000-0000-4000-8000-000000000002";
    let body = "12070000-0000-4000-8000-000000000003";
    let class = "12070000-0000-4000-8000-000000000004";
    let alias = "12070000-0000-4000-8000-000000000005";
    let shop = |id: &str, name: &str| {
        TestElement::new("ShopBackup")
            .attribute("ID", format!("{root},{body},{id},{ENTITY}"))
            .attribute("SuperName", format!("Root,Body,{name},SCShop_Food"))
            .attribute("ShopName", "FixtureLabel")
    };
    let shops = TestElement::new("ShopBackups")
        .child(shop(class, "Hall"))
        .child(shop(alias, "Alias"));
    let layer = TestElement::new("LayerBackup")
        .attribute("PlatformName", "FixtureSystem")
        .child(shops);
    TestElement::new("BackupData")
        .child(TestElement::new("LayerBackups").child(layer))
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little)
}
