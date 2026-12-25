// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{Archive, CancelToken, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestCargoGridLayout, TestEntry, TestInstance, TestRecord,
    TestStruct, TestType, TestValue, cargo_grid_facility_database_for,
};

use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const OWNER: u128 = 0x1600_0000_0000_4000_8000_0000_0000_0001;
const MAKER: u128 = 0x1600_0000_0000_4000_8000_0000_0000_0002;
const ENTITY: &str = "EntityClassDefinition";
const VEHICLE: &str = "VehicleComponentParams";
const ATTACHMENT: &str = "SAttachableComponentParams";
const MANUFACTURER: &str = "SCItemManufacturer";
const TAGS: &str = "Paint_First  Paint_Second";

fn database() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .structure(TestStruct::new("Component"))
        .structure(
            TestStruct::new(VEHICLE)
                .parent("Component")
                .field("vehicleName", TestType::Locale)
                .field("vehicleRole", TestType::Locale)
                .field("vehicleDescription", TestType::Locale)
                .field(
                    "manufacturer",
                    TestType::ReferenceTo(MANUFACTURER.to_owned()),
                ),
        )
        .structure(TestStruct::new("Attachment").field("Tags", TestType::String))
        .structure(
            TestStruct::new(ATTACHMENT)
                .parent("Component")
                .field("AttachDef", TestType::Class("Attachment".to_owned())),
        )
        .structure(TestStruct::new(MANUFACTURER))
        .structure(TestStruct::new(ENTITY).array(
            "Components",
            TestType::StrongPointer("Component".to_owned()),
        ))
        .record(ship("IndexOne"))
        .record(ship("IndexTwo"))
        .record(TestRecord::new(
            MAKER,
            MANUFACTURER,
            "SCItemManufacturer.Example",
            "libs/foundry/records/scitemmanufacturer/example.xml",
        ))
}

fn ship(class: &str) -> TestRecord {
    let vehicle = TestInstance::new(VEHICLE)
        .value("vehicleName", TestValue::text("@ship"))
        .value("vehicleDescription", TestValue::text("@description"))
        .value("vehicleRole", TestValue::text("@role"))
        .value("manufacturer", TestValue::Reference(MAKER));
    let definition = TestInstance::new("Attachment").value("Tags", TestValue::text(TAGS));
    let attachment =
        TestInstance::new(ATTACHMENT).value("AttachDef", TestValue::Struct(definition));
    TestRecord::new(
        OWNER,
        ENTITY,
        format!("{ENTITY}.{class}"),
        format!("libs/foundry/records/entities/spaceships/{class}.xml"),
    )
    .value(
        "Components",
        TestValue::Array(vec![
            TestValue::Struct(vehicle),
            TestValue::Struct(attachment),
        ]),
    )
}

fn open(folder: &Path, database: &DataForgeBuilder) -> TestResult<Archive> {
    let path = folder.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"ship=Freighter\nrole=Transport\ndescription=Unused\n",
        ))
        .entry(
            TestEntry::stored(Language::German.global_ini_path(), b"ship=Frachter\n").encrypted(),
        )
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn localized_scope_preserves_physical_ships_and_text_tables() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), &database())?;
    let languages = [Language::French, Language::English];
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    let read = |parsed: &ParsedCatalogQueries<'_>| {
        parsed.with_ship_sources(CatalogRecordSelection::All, None, |ships| {
            assert_eq!(ships.rows().len(), 2);
            assert_eq!(ships.requested_languages(), session.languages());
            assert_eq!(ships.available_languages(), [Language::English]);
            assert!(
                ships
                    .public_names()
                    .iter()
                    .any(|name| name.translations().value().is_some())
            );
            format!("{ships:?}")
        })
    };
    let expected = read(&session.parsed(None)?)?;
    assert_eq!(session.with_localized_queries(None, read)?, expected);
    Ok(())
}

#[test]
fn guid_selection_preserves_physical_ships_and_only_registers_requested_names() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), &database())?;
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let session = CatalogQuerySession::open(&archive, languages, None)?;
    let parsed = session.parsed(None)?;
    let guid = "16000000-0000-4000-8000-000000000001".parse()?;
    let maker = "16000000-0000-4000-8000-000000000002".parse()?;
    let selected = CatalogRecordSelection::Guid(guid);
    parsed.with_ship_index(selected, None, |snapshot| -> TestResult {
        assert!(matches!(
            snapshot.availability(),
            DatasetAvailability::Available
        ));
        assert_eq!(snapshot.requested_languages(), &[Language::English]);
        assert_eq!(snapshot.available_languages(), &[Language::English]);
        assert_eq!(snapshot.public_names().len(), 1);
        assert!(snapshot.game_texts().is_empty());
        assert_eq!(snapshot.source_inventory().source_count(), 0);
        let [first, second] = snapshot.rows() else {
            return Err("both physical owners of the GUID must survive".into());
        };
        assert_eq!(first.guid().value(), Some(&guid));
        assert_eq!(first.record_index().value(), Some(&0));
        assert_eq!(second.record_index().value(), Some(&1));
        assert_eq!(first.class_name().value(), Some(&"IndexOne"));
        assert_eq!(second.class_name().value(), Some(&"IndexTwo"));
        assert_eq!(first.manufacturer_guid().value(), Some(&maker));
        assert_eq!(first.attachment_tags().value(), Some(&TAGS));
        let name = first.name().value().ok_or("public name")?;
        let translations = snapshot
            .public_name(name)
            .and_then(|row| row.translations().value())
            .ok_or("translations")?;
        assert_eq!(translations.len(), 1);
        let english = translations
            .get(Language::English.code())
            .ok_or("English")?;
        assert_eq!(
            english.source_text.value().map(AsRef::as_ref),
            Some("Freighter")
        );
        Ok(())
    })??;
    parsed.with_ship_index(CatalogRecordSelection::RecordIndex(1), None, |snapshot| {
        assert_eq!(snapshot.rows().len(), 1);
        assert_eq!(snapshot.rows()[0].record_index().value(), Some(&1));
    })?;
    Ok(())
}

#[test]
fn cargo_and_playability_match_sources_and_unreadable_storage_blocks_coverage() -> TestResult {
    for layout in [
        TestCargoGridLayout::Invisible,
        TestCargoGridLayout::UnreadableStorage,
    ] {
        let folder = tempfile::tempdir()?;
        let archive = open(folder.path(), &cargo_grid_facility_database_for(layout))?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selected = CatalogRecordSelection::All;
        parsed.with_ship_index(selected, None, |index| -> TestResult {
            let [row] = index.rows() else {
                return Err("one cargo host".into());
            };
            let complete = layout == TestCargoGridLayout::Invisible;
            assert_eq!(row.cargo_scu_complete(), complete);
            if complete {
                assert_eq!(row.cargo_scu().value(), Some(&4.0));
                assert_eq!(row.cargo_by_use().freight_scu().value(), Some(&4.0));
                assert_eq!(row.cargo_by_use().crafting_scu().value(), Some(&0.0));
                assert_eq!(row.cargo_by_use().mining_scu().value(), Some(&0.0));
                assert_eq!(row.cargo_grids_with_issue().value(), Some(&0));
            } else {
                assert_eq!(row.cargo_grids_with_issue().value(), Some(&2));
                assert_eq!(row.cargo_by_use().freight_scu().value(), None);
                assert_eq!(index.coverage().incomplete_fields, [0]);
                assert!(!index.dependency_coverage().is_complete());
            }
            parsed.with_ship_sources(selected, None, |full| -> TestResult {
                let [source] = full.rows() else {
                    return Err("one source owner".into());
                };
                assert_eq!(row.cargo_by_use(), source.cargo().by_use());
                assert_eq!(row.cargo_scu().state(), source.cargo().scu().state());
                assert_eq!(row.cargo_scu().value(), source.cargo().scu().value());
                assert_eq!(
                    row.cargo_grids_with_issue().value(),
                    source.cargo().grids_with_issue().value()
                );
                assert_eq!(row.playability().value(), source.playability().value());
                Ok(())
            })?
        })??;
    }
    Ok(())
}

#[test]
fn ambiguous_or_restricted_storage_never_certifies_freight() -> TestResult {
    for layout in [
        TestCargoGridLayout::DuplicateStorage,
        TestCargoGridLayout::AmbiguousContainer,
        TestCargoGridLayout::WrongContainerType,
        TestCargoGridLayout::InventoryOnly {
            always_open: true,
            exclude_cargo: true,
        },
    ] {
        let folder = tempfile::tempdir()?;
        let archive = open(folder.path(), &cargo_grid_facility_database_for(layout))?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        session.parsed(None)?.with_ship_index(
            CatalogRecordSelection::All,
            None,
            |index| -> TestResult {
                let [row] = index.rows() else {
                    return Err("one cargo host".into());
                };
                let split = row.cargo_by_use();
                assert!(!split.is_complete());
                assert_eq!(split.freight_scu().value(), None);
                assert_eq!(split.crafting_scu().value(), None);
                assert_eq!(split.mining_scu().value(), None);
                assert_eq!(index.coverage().incomplete_fields, [0]);
                if matches!(layout, TestCargoGridLayout::InventoryOnly { .. }) {
                    assert_eq!(row.cargo_scu().value(), Some(&4.0));
                    assert!(row.cargo_scu_complete());
                }
                Ok(())
            },
        )??;
    }
    Ok(())
}

#[path = "ship_index_value_tests.rs"]
mod values;

#[test]
fn missing_record_skips_locale_and_cancellation_prevents_publication() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), &database())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let missing = CatalogRecordSelection::RecordIndex(u32::MAX);
    let cancel = CancelToken::new();
    parsed
        .values_only()
        .with_ship_index(missing, None, |snapshot| {
            assert!(snapshot.rows.is_empty(), "missing physical index");
            assert!(snapshot.available_languages.is_empty(), "no locale read");
        })?;
    let result = parsed.with_ship_index(missing, Some(&cancel), |snapshot| {
        assert!(snapshot.rows().is_empty());
        assert_eq!(snapshot.coverage().unreadable_headers, Vec::<u32>::new());
        assert_eq!(snapshot.available_languages(), []);
        cancel.cancel();
    });
    assert!(matches!(result, Err(CatalogError::Cancelled)));
    let mut called = false;
    let result = parsed.with_ship_index(CatalogRecordSelection::All, Some(&cancel), |_| {
        called = true;
    });
    assert!(matches!(result, Err(CatalogError::Cancelled)));
    assert!(!called);
    Ok(())
}
