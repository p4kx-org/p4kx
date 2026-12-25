// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::LootDefinitionKind;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn values_omit_optional_weight_observations_and_mark_empty_tables() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("source.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let kind = LootDefinitionKind::Table;
    let all = CatalogRecordSelection::All;
    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_loot_definitions(kind, all, None, |values| -> TestResult {
            assert_eq!(values.tables.len(), 2, "empty and weighted table");
            let empty = values
                .tables
                .iter()
                .find(|row| row.value.entries.is_empty())
                .ok_or("empty table")?;
            assert_eq!(
                serde_json::to_value(empty)?
                    .get("evidence")
                    .and_then(serde_json::Value::as_str),
                Some("unassessed"),
                "standalone empty table"
            );
            assert_eq!(
                values
                    .tables
                    .iter()
                    .map(|row| row.value.entries.len())
                    .sum::<usize>(),
                1,
                "one weighted entry"
            );
            Ok(())
        })??;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "no optional weight coordinates"
    );
    parsed.with_loot_definitions(kind, all, None, |_| ())?;
    assert!(
        OriginalValueFact::observation_count() > before,
        "checked weight coordinates"
    );
    Ok(())
}

fn database() -> DataForgeBuilder {
    let record = |id, name: &str, entries| {
        TestRecord::new(
            id,
            "LootTableV3Record",
            format!("LootTableV3Record.{name}"),
            format!("libs/foundry/records/lootgeneration/loottables/{name}.xml"),
        )
        .value(
            "lootTable",
            TestValue::Struct(
                TestInstance::new("LootTableV3").value("lootArchetypes", TestValue::Array(entries)),
            ),
        )
    };
    let entry = TestValue::Struct(
        TestInstance::new("LootTableV3Entry").value("weight", TestValue::Single(1.0)),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("LootTableV3Record")
                .field("lootTable", TestType::Class("LootTableV3".to_owned())),
        )
        .structure(TestStruct::new("LootTableV3").array(
            "lootArchetypes",
            TestType::Class("LootTableV3Entry".to_owned()),
        ))
        .structure(TestStruct::new("LootTableV3Entry").field("weight", TestType::Single))
        .record(record(1, "weighted", vec![entry]))
        .record(record(2, "empty", Vec::new()))
}
