// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::mission_definitions::{
    MissionDefinitionFamily, MissionDefinitionRows, MissionDefinitionSelection,
    MissionDefinitionSnapshot, MissionDefinitionValues, MissionItemDefinition,
    MissionModuleDeclaration,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogOptions, Language};
use p4kx_extraction::{Archive, DataForgeEntry, EvidenceStatus};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};
use serde::Serialize;
use serde_json::Value;

use super::fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use super::{Route, TestResult, record_values};
use crate::sdk_marker_values as markers;

const SCENARIOS: &str = "/definitions/missionScenarios";
const MODULES: &str = "/definitions/missionModuleDeclarations";
const ITEMS: &str = "/definitions/missionItems";
const ALTERNATIVES: &str = "MissionStringVariants";
const ALTERNATIVE: &str = "MissionStringVariant";
const MODULE_BASE: &str = "ModuleDeclarationType_Base";
const MODULE_LOCATION: &str = "ModuleDeclarationType_Location";
const ITEM_KEY: &str = "FixtureMissionItem";

pub(super) fn read() -> TestResult<[Route; 3]> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data\\Game2.dcb", database().build()).encrypted())
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"FixtureMissionItem=Original mission item\n",
        ))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, CatalogOptions::new(UNIX_EPOCH))?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_mission_definitions(
        MissionDefinitionSelection::new(
            MissionDefinitionFamily::Modules,
            CatalogRecordSelection::RecordIndex(0),
        ),
        None,
        |snapshot| assert_wrong_owner(&snapshot),
    )??;
    session.with_localized_queries(None, |shared| {
        let read = |family| {
            let selection = MissionDefinitionSelection::new(family, CatalogRecordSelection::All);
            parsed.with_mission_definitions(selection, None, |snapshot| -> TestResult<Route> {
                shared
                    .values_only()
                    .with_mission_definitions(selection, None, |values| {
                        check_values(&snapshot, &values)
                    })??;
                witness(&catalog, &snapshot)
            })
        };
        Ok([
            read(MissionDefinitionFamily::Scenarios)??,
            read(MissionDefinitionFamily::Modules)??,
            read(MissionDefinitionFamily::Items)??,
        ])
    })
}

fn assert_wrong_owner(snapshot: &MissionDefinitionSnapshot<'_>) -> TestResult {
    let MissionDefinitionRows::Modules(rows) = &snapshot.rows else {
        return Err("the selected module family".into());
    };
    assert!(
        rows.is_empty(),
        "an index in another family admits no module"
    );
    assert_no_locale(snapshot);
    Ok(())
}

fn witness(
    catalog: &FixtureCatalogs,
    snapshot: &MissionDefinitionSnapshot<'_>,
) -> TestResult<Route> {
    assert_marker_inventory(&snapshot.source_inventory);
    match &snapshot.rows {
        MissionDefinitionRows::Scenarios(rows) => {
            let [row] = rows.as_slice() else {
                return Err("one physical mission scenario".into());
            };
            assert_eq!(
                row.header().record_index().value(),
                Some(&0),
                "physical scenario index"
            );
            assert!(
                !row.authored_fields().roots().is_empty(),
                "raw scenario member is available"
            );
            assert_no_locale(snapshot);
            parity(&catalog.markers, SCENARIOS, rows)
        }
        MissionDefinitionRows::Modules(rows) => {
            let [row] = rows.as_slice() else {
                return Err("one physical module declaration".into());
            };
            assert_no_locale(snapshot);
            check_module(row, catalog)?;
            parity(&catalog.markers, MODULES, rows)
        }
        MissionDefinitionRows::Items(rows) => {
            let [row] = rows.as_slice() else {
                return Err("one physical mission item".into());
            };
            check_item(row, snapshot, &catalog.markers)?;
            parity(&catalog.markers, ITEMS, rows)
        }
        _ => Err("unexpected original mission definition family".into()),
    }
}

fn check_module(row: &MissionModuleDeclaration<'_>, catalogs: &FixtureCatalogs) -> TestResult {
    let module = row.module();
    assert_eq!(
        module.value().copied(),
        Some("FixtureModule"),
        "authored module name"
    );
    assert_eq!(
        module.origin().contains_encrypted_source(),
        Some(true),
        "encrypted owner"
    );
    assert!(
        module.origin().source_set_complete() && module.origin().source_uses_refs().is_empty(),
        "the original encrypted module name retains a complete marker"
    );
    catalogs.assert_payload(&format!("{MODULES}/rows/0/module"))?;
    let location = row.module_type().value().ok_or("authored module type")?;
    let persistence = location
        .is_persistent()
        .ok_or("authored location persistence")?;
    assert_eq!(persistence.value(), Some(&true), "typed location variant");
    Ok(())
}

fn check_item(
    row: &MissionItemDefinition<'_>,
    snapshot: &MissionDefinitionSnapshot<'_>,
    catalog: &Value,
) -> TestResult {
    let alternatives = row
        .string_variants()
        .value()
        .and_then(|value| value.variants().value())
        .ok_or("authored mission item alternatives")?;
    let [alternative] = alternatives.as_slice() else {
        return Err("one original text alternative".into());
    };
    let reference = alternative
        .value()
        .and_then(|row| row.string().value())
        .ok_or("protected reference")?;
    let resolved = snapshot
        .game_text(reference)
        .ok_or("the selected protected text")?;
    assert_eq!(
        resolved.key().value().copied(),
        Some(ITEM_KEY),
        "authored localization key"
    );
    assert_eq!(
        catalog.pointer("/texts/gameTexts"),
        Some(&serde_json::to_value(&snapshot.game_texts)?),
        "the selected protected texts match the canonical text table"
    );
    assert_eq!(
        snapshot.available_languages,
        [Language::English],
        "mission items open the requested available locale"
    );
    Ok(())
}

fn assert_no_locale(snapshot: &MissionDefinitionSnapshot<'_>) {
    assert!(
        snapshot.requested_languages.contains(&Language::English),
        "the session requests the installed English fixture language"
    );
    assert!(
        snapshot.available_languages.is_empty() && snapshot.game_texts.is_empty(),
        "the nonlocalized selection does not read the installed English locale"
    );
}

fn parity<Row: schemars::JsonSchema + Serialize>(
    catalog: &Value,
    path: &'static str,
    rows: &[Row],
) -> TestResult<Route> {
    let expected = catalog
        .pointer(&format!("{path}/rows"))
        .ok_or("canonical typed rows")?;
    assert_eq!(
        &serde_json::to_value(rows)?,
        expected,
        "exact producer parity for {path}"
    );
    Route::queried_rows(path, rows, None)
}

fn database() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("MissionScenario").field("track_progress", TestType::Bool))
        .structure(TestStruct::new(MODULE_BASE))
        .structure(
            TestStruct::new(MODULE_LOCATION)
                .parent(MODULE_BASE)
                .field("isPersistent", TestType::Bool),
        )
        .structure(
            TestStruct::new("ModuleDeclaration")
                .field("module", TestType::String)
                .field(
                    "moduleType",
                    TestType::StrongPointer(MODULE_BASE.to_owned()),
                ),
        )
        .structure(TestStruct::new(ALTERNATIVE).field("string", TestType::Locale))
        .structure(
            TestStruct::new(ALTERNATIVES)
                .array("variants", TestType::Class(ALTERNATIVE.to_owned())),
        )
        .structure(
            TestStruct::new("MissionItem")
                .field("weighting", TestType::Single)
                .field("stringVariants", TestType::Class(ALTERNATIVES.to_owned())),
        )
        .record(
            TestRecord::new(
                1,
                "MissionScenario",
                "MissionScenario.Fixture",
                "libs/foundry/records/fixture/scenario.xml",
            )
            .value("track_progress", TestValue::Bool(false)),
        )
        .record(module_record())
        .record(item_record())
}

fn module_record() -> TestRecord {
    let location = TestInstance::new(MODULE_LOCATION).value("isPersistent", TestValue::Bool(true));
    TestRecord::new(
        2,
        "ModuleDeclaration",
        "ModuleDeclaration.Fixture",
        "libs/foundry/records/fixture/module.xml",
    )
    .value("module", TestValue::text("FixtureModule"))
    .value("moduleType", TestValue::Struct(location))
}

fn item_record() -> TestRecord {
    let alternative = TestInstance::new(ALTERNATIVE).value("string", TestValue::text(ITEM_KEY));
    let alternatives = TestInstance::new(ALTERNATIVES).value(
        "variants",
        TestValue::Array(vec![TestValue::Struct(alternative)]),
    );
    TestRecord::new(
        3,
        "MissionItem",
        "MissionItem.Fixture",
        "libs/foundry/records/fixture/item.xml",
    )
    .value("weighting", TestValue::Single(1.0))
    .value("stringVariants", TestValue::Struct(alternatives))
}

fn check_values(
    checked: &MissionDefinitionSnapshot<'_>,
    values: &MissionDefinitionValues<'_>,
) -> TestResult {
    use MissionDefinitionRows::{Items, Modules, Scenarios};

    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "definition evidence"
    );
    record_values::check_selection(&checked.coverage, &values.selection);
    record_values::check_availability(checked.availability, values.availability)?;
    assert_eq!(values.build, checked.build, "Archive build");
    assert_eq!(
        values.requested_languages, checked.requested_languages,
        "requested locales"
    );
    assert_eq!(
        values.available_languages, checked.available_languages,
        "installed locales"
    );
    assert_eq!(
        values.localization_notes, checked.localization_notes,
        "localization notes"
    );
    markers::check(&checked.game_texts, &values.game_texts)?;
    match (&checked.rows, &values.rows) {
        (Scenarios(left), Scenarios(right)) => markers::check(left, right),
        (Modules(left), Modules(right)) => markers::check(left, right),
        (Items(left), Items(right)) => {
            markers::check(left, right)?;
            let reference = right
                .first()
                .and_then(|row| row.string_variants().value())
                .and_then(|group| group.variants().value())
                .and_then(|rows| rows.first())
                .and_then(|slot| slot.value())
                .and_then(|variant| variant.string().value())
                .ok_or("protected item name")?;
            let text = values.game_text(reference).ok_or("item localization")?;
            assert_eq!(text.key().value().copied(), Some(ITEM_KEY), "protected key");
            Ok(())
        }
        _ => Err("mission family changed".into()),
    }
}
