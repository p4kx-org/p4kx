// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::mission_properties::{
    DeclarationBinding, MissionPropertyConfiguration, MissionPropertyOwnerFamily,
    MissionPropertySelection, MissionPropertySnapshot, PropertySelection, SourcePayload,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, Language};
use p4kx_extraction::{Archive, DataForgeEntry, EntryReadError, find_entry, read_bytes};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};
use serde_json::Value;

use super::super::fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use super::{Route, TestResult};

pub(super) const DATASET: &str = "/configurations/missionProperties";
const BROKER: MissionPropertyOwnerFamily = MissionPropertyOwnerFamily::MissionBrokerEntries;
const TEMPLATE: MissionPropertyOwnerFamily = MissionPropertyOwnerFamily::ContractTemplates;
const BROKER_TYPE: &str = "MissionBrokerEntry";
const TEMPLATE_TYPE: &str = "ContractTemplate";
const PROPERTY: &str = "MissionProperty";
const OBJECTIVE: &str = "MissionObjective";

pub(super) fn read() -> TestResult<Route> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("mission_properties.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()).encrypted())
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"FixtureLocale=Unrelated locale\n",
        ))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    let mut rows = Vec::new();
    for family in [TEMPLATE, BROKER] {
        let selection = MissionPropertySelection::new(family, CatalogRecordSelection::All);
        rows.extend(parsed.with_mission_properties(selection, None, |snapshot| {
            check_family(&catalog, family, snapshot)
        })??);
    }
    let exact = MissionPropertySelection::new(TEMPLATE, CatalogRecordSelection::RecordIndex(1));
    parsed
        .with_mission_properties(exact, None, |snapshot| check_exact_owner(&snapshot, &rows))??;
    let wrong = MissionPropertySelection::new(TEMPLATE, CatalogRecordSelection::RecordIndex(0));
    parsed.with_mission_properties(wrong, None, |snapshot| check_wrong_owner(&snapshot))?;
    assert_eq!(
        serde_json::to_value(&rows)?,
        *catalog
            .markers
            .pointer("/configurations/missionProperties/rows")
            .ok_or("canonical property table")?,
        "one route across both families preserves canonical order, rows and per-value provenance",
    );
    Route::queried_rows(DATASET, &rows, None)
}

fn check_family(
    catalog: &FixtureCatalogs,
    family: MissionPropertyOwnerFamily,
    snapshot: MissionPropertySnapshot<'_>,
) -> TestResult<Vec<MissionPropertyConfiguration>> {
    let definitions = match family {
        MissionPropertyOwnerFamily::ContractTemplates => "/definitions/contractTemplates/rows",
        MissionPropertyOwnerFamily::MissionBrokerEntries => {
            "/definitions/missionBrokerEntries/rows"
        }
        _ => return Err("unexpected owner family".into()),
    };
    let owners = catalog
        .markers
        .pointer(definitions)
        .and_then(Value::as_array)
        .ok_or("canonical owners")?;
    assert_eq!(
        snapshot.sources.len(),
        owners.len(),
        "every admitted owner has one arena"
    );
    assert_eq!(
        snapshot.coverage.skipped_leftovers,
        usize::from(matches!(
            family,
            MissionPropertyOwnerFamily::ContractTemplates
        )),
        "only the Template family skips the development owner"
    );
    for source in &snapshot.sources {
        let index = u64::from(source.owner.physical().record_index());
        let (position, original) = owners
            .iter()
            .enumerate()
            .find(|(_, owner)| {
                owner.pointer("/recordIndex/value").and_then(Value::as_u64) == Some(index)
            })
            .ok_or("canonical definition for the original physical owner")?;
        assert_eq!(
            serde_json::to_value(&source.arena)?,
            *original.get("source").ok_or("the original arena")?,
            "the exact owner Graph keeps canonical indexes, original shapes and origins",
        );
        let owner_path = format!("{definitions}/{position}/source/values");
        check_property_links(&snapshot, index, catalog, &owner_path)?;
    }
    assert!(
        snapshot.coverage.unreadable_headers.is_empty()
            && snapshot.coverage.unreadable_bodies.is_empty()
            && snapshot.coverage.incomplete_fields.is_empty(),
        "all original owners and retained fields are readable",
    );
    assert_marker_inventory(&snapshot.source_inventory);
    Ok(snapshot.rows)
}

fn check_property_links(
    snapshot: &MissionPropertySnapshot<'_>,
    index: u64,
    catalogs: &FixtureCatalogs,
    owner_path: &str,
) -> TestResult<()> {
    let source = snapshot
        .sources
        .iter()
        .find(|source| u64::from(source.owner.physical().record_index()) == index)
        .ok_or("the requested source arena")?;
    let mut found = 0;
    for row in snapshot
        .rows
        .iter()
        .filter(|row| u64::from(row.owner().physical().record_index()) == index)
    {
        let DeclarationBinding::Present { field } = row.declaration() else {
            return Err("the fixture has an original property declaration".into());
        };
        let field = source
            .arena
            .field(*field)
            .ok_or("typed declaration resolves in the arena")?;
        assert!(
            matches!(
                field.name().value().copied(),
                Some("contractProperties" | "properties")
            ),
            "the binding keeps the original property field",
        );
        for property in row.properties() {
            let value = source
                .arena
                .value(*property)
                .ok_or("typed original property node")?;
            let cell = value.original().value();
            assert!(
                matches!(cell.value(), Some(SourcePayload::Struct { .. })),
                "the property link resolves to the exact original structure",
            );
            let origin = cell.origin();
            assert_eq!(
                origin.contains_encrypted_source(),
                Some(true),
                "encrypted original property"
            );
            assert!(
                origin.source_set_complete(),
                "complete original source receipt"
            );
            assert!(
                origin.source_uses_refs().is_empty(),
                "the public property exposes an encryption marker"
            );
            let path = format!("{owner_path}/{}/value", property.value_index());
            catalogs.assert_payload(&path)?;
            found += usize::from(matches!(row.selection(), PropertySelection::Selected));
        }
    }
    assert_eq!(found, 1, "the owner has one selected root property");
    Ok(())
}

fn check_exact_owner(
    snapshot: &MissionPropertySnapshot<'_>,
    all: &[MissionPropertyConfiguration],
) -> TestResult<()> {
    let [source] = snapshot.sources.as_slice() else {
        return Err("the exact Record selection must return only its physical arena".into());
    };
    assert_eq!(
        source.owner.physical().record_index(),
        1,
        "physical Template owner"
    );
    let expected: Vec<_> = all
        .iter()
        .filter(|row| row.owner().physical().record_index() == 1)
        .collect();
    assert_eq!(
        serde_json::to_value(&snapshot.rows)?,
        serde_json::to_value(expected)?,
        "the exact owner keeps its rows and source coordinates",
    );
    Ok(())
}

fn check_wrong_owner(snapshot: &MissionPropertySnapshot<'_>) {
    assert!(
        snapshot.rows.is_empty(),
        "the other Record family is excluded"
    );
    assert!(
        snapshot.sources.is_empty(),
        "no arena is read for an excluded Record"
    );

    assert_eq!(
        snapshot.coverage.unreadable_bodies.as_slice(),
        &[] as &[u32],
        "the other family is excluded before body reads",
    );
}

#[test]
fn property_owners_are_read_with_an_unreadable_requested_language() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("locked-locale.p4k");
    let locale = Language::English.global_ini_path();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()))
        .entry(TestEntry::stored(locale, b"FixtureLocale=Locked language\n").encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, None)?;
    let entry = find_entry(&archive, locale).ok_or("encrypted fixture locale")?;
    assert!(
        matches!(read_bytes(&archive, entry, 0, 1), Err(EntryReadError::Archive(error)) if error.is_key_required()),
        "the requested language cannot be read with this archive key"
    );
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let visited = session.visit_mission_properties(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(&snapshot.source_inventory);
            Ok(())
        },
    )?;
    assert!(
        visited.owner_count > 0,
        "the owner visitor also succeeds with a locked locale"
    );
    for family in [TEMPLATE, BROKER] {
        let selection = MissionPropertySelection::new(family, CatalogRecordSelection::All);
        session.with_mission_properties(selection, None, |snapshot| {
            assert!(
                !snapshot.rows.is_empty(),
                "the selected property owners were read"
            );
            assert_marker_inventory(&snapshot.source_inventory);
        })?;
    }
    Ok(())
}

fn database() -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(TEMPLATE_TYPE)
                .field("notForRelease", TestType::Bool)
                .array("contractProperties", pointer(PROPERTY))
                .array("objectiveTokens", pointer(OBJECTIVE)),
        )
        .structure(
            TestStruct::new(BROKER_TYPE)
                .field("debugName", TestType::String)
                .array("properties", pointer(PROPERTY)),
        )
        .structure(
            TestStruct::new(PROPERTY)
                .field("missionVariableName", TestType::String)
                .field("extendedTextToken", TestType::String),
        )
        .structure(
            TestStruct::new(OBJECTIVE)
                .field("id", TestType::Guid)
                .array("properties", pointer(PROPERTY)),
        )
        .record(
            TestRecord::new(
                3,
                BROKER_TYPE,
                "MissionBrokerEntry.Original",
                "libs/foundry/records/missionbroker/original.xml",
            )
            .value("debugName", TestValue::text("Broker"))
            .value("properties", properties("BrokerValue")),
        )
        .record(template(2, "first"))
        .record(template(2, "second"))
        .record(template(4, "dev_temp"))
        .build()
}

fn template(id: u128, name: &str) -> TestRecord {
    let objective =
        TestInstance::new(OBJECTIVE).value("properties", properties("OutsideSelection"));
    TestRecord::new(
        id,
        TEMPLATE_TYPE,
        format!("ContractTemplate.{name}"),
        format!("libs/foundry/records/contracts/contracttemplates/{name}.xml"),
    )
    .value("notForRelease", TestValue::Bool(false))
    .value("contractProperties", properties(name))
    .value(
        "objectiveTokens",
        TestValue::Array(vec![TestValue::Struct(objective)]),
    )
}

fn pointer(name: &str) -> TestType {
    TestType::StrongPointer(name.to_owned())
}

fn properties(name: &str) -> TestValue {
    let property = TestInstance::new(PROPERTY)
        .value("missionVariableName", TestValue::text(name))
        .value("extendedTextToken", TestValue::text(""));
    TestValue::Array(vec![TestValue::Struct(property)])
}
