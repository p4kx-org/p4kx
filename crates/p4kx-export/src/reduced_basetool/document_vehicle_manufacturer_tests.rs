// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Ship manufacturer joins across the catalog, Basetool and SDK.

use std::path::Path;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, Guid};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestRecord, TestStruct,
    TestType, TestValue,
};
use serde_json::Value;

use super::TestResult;
use crate::CatalogOptions;
use crate::catalog_queries::equipment::ShipManufacturerValue;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

const MAKER: &str = "SCItemManufacturer";
const VEHICLE: &str = "VehicleComponentParams";
const ATTACHMENT: &str = "SAttachableComponentParams";
const SHARED_CODE: &str = "TEST";
const SHIP_ID: u128 = 10;

#[derive(Clone, Copy)]
struct Manufacturer {
    id: u128,
    name: &'static str,
    code: &'static str,
}

const VEHICLE_MAKER: Manufacturer = Manufacturer {
    id: 12,
    name: "FixtureBuilder",
    code: SHARED_CODE,
};
const ATTACHMENT_MAKER: Manufacturer = Manufacturer {
    id: 11,
    name: "FixtureSupplier",
    code: SHARED_CODE,
};
const FIRST_LOGO: Manufacturer = Manufacturer {
    id: 13,
    name: "FixtureLogoA",
    code: "",
};
const SECOND_LOGO: Manufacturer = Manufacturer {
    id: 14,
    name: "FixtureLogoB",
    code: "",
};

impl Manufacturer {
    fn guid(self) -> TestResult<Guid> {
        Ok(format!("00000000-0000-0000-0000-{:012x}", self.id).parse()?)
    }

    fn logo(self) -> String {
        format!("Fixture/{}.tif", self.name)
    }

    fn record(self) -> TestRecord {
        let name = self.name;
        TestRecord::new(
            self.id,
            MAKER,
            format!("{MAKER}.{name}"),
            format!("libs/foundry/records/scitemmanufacturer/{name}.xml"),
        )
        .value("Code", TestValue::text(self.code))
        .value("Logo", TestValue::text(self.logo()))
    }
}

fn database() -> DataForgeBuilder {
    let maker = || TestType::ReferenceTo(MAKER.to_owned());
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(MAKER)
                .field("Code", TestType::String)
                .field("Logo", TestType::String),
        )
        .structure(TestStruct::new("DataForgeComponentParams"))
        .structure(
            TestStruct::new("EntityClassDefinition")
                .field("Category", TestType::String)
                .array(
                    "Components",
                    TestType::StrongPointer("DataForgeComponentParams".to_owned()),
                ),
        )
        .structure(
            TestStruct::new(VEHICLE)
                .parent("DataForgeComponentParams")
                .field("vehicleDefinition", TestType::String)
                .field("manufacturer", maker()),
        )
        .structure(
            TestStruct::new(ATTACHMENT)
                .parent("DataForgeComponentParams")
                .field("AttachDef", TestType::Class("SItemDefinition".to_owned())),
        )
        .structure(TestStruct::new("SItemDefinition").field("Manufacturer", maker()))
}

fn open(folder: &Path, makers: &[Manufacturer]) -> TestResult<Archive> {
    let mut source = database();
    for maker in makers {
        source = source.record(maker.record());
    }
    let vehicle = TestInstance::new(VEHICLE)
        .value(
            "vehicleDefinition",
            TestValue::text(super::READABLE_IMPLEMENTATION),
        )
        .value("manufacturer", TestValue::Reference(VEHICLE_MAKER.id));
    let definition = TestInstance::new("SItemDefinition")
        .value("Manufacturer", TestValue::Reference(ATTACHMENT_MAKER.id));
    let attachment =
        TestInstance::new(ATTACHMENT).value("AttachDef", TestValue::Struct(definition));
    let ship = TestEntity::new(SHIP_ID, "FixtureShip", format!("{}.xml", super::SHIP_PATH))
        .component(TestValue::Struct(attachment))
        .component(TestValue::Struct(vehicle));
    let path = folder.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            source.record(ship.record()).build(),
        ))
        .entry(super::readable_entry(super::BASE))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn repeated_manufacturer_codes_keep_independent_ship_roles_and_logos() -> TestResult {
    for makers in [
        [ATTACHMENT_MAKER, FIRST_LOGO, VEHICLE_MAKER, SECOND_LOGO],
        [SECOND_LOGO, VEHICLE_MAKER, FIRST_LOGO, ATTACHMENT_MAKER],
    ] {
        let scratch = tempfile::tempdir()?;
        let archive = open(scratch.path(), &makers)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let built = crate::build_catalog(&archive, &CatalogOptions::new(UNIX_EPOCH))?;
        let markers: Value = serde_json::from_slice(built.json())?;
        let standard = markers.get("catalog").ok_or("standard payload")?;
        let document = super::publish(scratch.path(), &archive)?;
        let reduced = document.get("catalog").ok_or("Basetool payload")?;
        for (index, manufacturer) in makers.into_iter().enumerate() {
            let position = u32::try_from(index)?;
            verify_definition(&parsed, standard, reduced, manufacturer, position)?;
        }
        verify_index(&parsed)?;
        verify_ship(&parsed, standard, reduced, &makers)?;
    }
    Ok(())
}

fn verify_definition(
    parsed: &ParsedCatalogQueries<'_>,
    standard: &Value,
    reduced: &Value,
    manufacturer: Manufacturer,
    position: u32,
) -> TestResult {
    let guid = manufacturer.guid()?;
    let selection = CatalogRecordSelection::Guid(guid);
    let logo = manufacturer.logo();
    parsed.with_manufacturers(selection, None, |snapshot| -> TestResult {
        let [row] = snapshot.rows.as_slice() else {
            return Err("one manufacturer per selected GUID".into());
        };
        assert_eq!(row.source().guid().value(), Some(&guid));
        assert_eq!(row.source().record_index().value(), Some(&position));
        assert_eq!(row.code().value(), Some(&manufacturer.code));
        assert_eq!(row.logo().value().copied(), Some(logo.as_str()));
        Ok(())
    })??;
    let key = guid.to_string();
    for (catalog, expected_logo) in [(standard, Some(&logo)), (reduced, None)] {
        let rows = catalog
            .pointer("/definitions/manufacturers/rows")
            .and_then(Value::as_array)
            .ok_or("manufacturer definitions")?;
        let row = rows
            .iter()
            .find(|row| row["guid"]["value"] == key)
            .ok_or("manufacturer with original GUID")?;
        assert_eq!(row["recordIndex"]["value"], position);
        assert_eq!(row["className"]["value"], manufacturer.name);
        assert_eq!(
            row["code"]["state"], "present",
            "a stored empty code is present"
        );
        assert_eq!(row["code"]["value"], manufacturer.code);
        if let Some(expected) = expected_logo {
            assert_eq!(row["logo"]["value"], expected.as_str(), "logo for {guid}");
        }
    }
    Ok(())
}

fn verify_index(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    parsed.with_ship_index(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("one ship index entry".into());
            };
            assert_eq!(
                row.manufacturer_guid().value(),
                Some(&VEHICLE_MAKER.guid()?),
                "the ship index reports the vehicle component's manufacturer"
            );
            Ok(())
        },
    )?
}

fn verify_ship(
    parsed: &ParsedCatalogQueries<'_>,
    standard: &Value,
    reduced: &Value,
    makers: &[Manufacturer],
) -> TestResult {
    parsed.with_ships(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [ship] = snapshot.rows() else {
                return Err("one physical ship".into());
            };
            let roles = [
                (
                    "vehicleManufacturer",
                    ship.vehicle_manufacturer().manufacturer(),
                    VEHICLE_MAKER,
                ),
                (
                    "attachmentManufacturer",
                    ship.attachment_manufacturer().manufacturer(),
                    ATTACHMENT_MAKER,
                ),
            ];
            for (role, cell, expected) in roles {
                let Some(ShipManufacturerValue::Record(link)) = cell.value() else {
                    return Err(format!("expected {role} reference").into());
                };
                let guid = expected.guid()?;
                assert_eq!(link.guid().value(), Some(&guid), "{role}");
                let position = link.resolved_index().ok_or("resolved manufacturer")?;
                assert_eq!(
                    makers.get(usize::try_from(position)?).map(|maker| maker.id),
                    Some(expected.id),
                    "{role} resolves within the current archive"
                );
                let reference = &reduced["ships"][0][role]["manufacturer"]["value"];
                assert_eq!(reference["kind"], "record", "{role}");
                let key = guid.to_string();
                for target in [
                    &standard["ships"][0][role]["manufacturer"]["value"],
                    &reference["value"],
                ] {
                    assert_eq!(target["status"], "present", "{role}");
                    assert_eq!(target["guid"]["value"], key, "{role}");
                    assert_eq!(target["targetRecordIndex"]["value"], position, "{role}");
                }
            }
            Ok(())
        },
    )?
}
