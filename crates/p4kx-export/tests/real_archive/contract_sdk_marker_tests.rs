// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue, test_key, write_build_manifest,
};

use super::{TestResult, exercise, original};

#[test]
fn contract_sdk_marker_operands_match_filtered_full_original_slots() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    write_build_manifest(folder.path(), "fixture", "5.0.0", "1", "fixture-1")?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let tree = original(&forge, 0)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let counts = exercise(
        &archive,
        &entry,
        &session.parsed(None)?,
        &ArchiveWatch::new(&archive),
        &forge,
        &tree,
    )?;
    assert_eq!(counts.owner_rows, 2, "physical parent and sub-contract");
    assert_eq!(
        counts.logical_rows, 2,
        "parent and sub-contract key queries"
    );
    assert_eq!(
        counts.identity_cells, 8,
        "the parent and sub slot each retain their exact observed operand"
    );
    Ok(())
}

fn database() -> Vec<u8> {
    let sub = TestInstance::new("Contract")
        .value("id", TestValue::Guid(3))
        .value("debugName", TestValue::text("Sub"));
    let parent = TestInstance::new("Contract")
        .value("id", TestValue::Guid(2))
        .value("debugName", TestValue::text("Root"))
        .value(
            "subContracts",
            TestValue::Array(vec![TestValue::Struct(sub)]),
        );
    let handler = TestInstance::new("Handler").value(
        "contracts",
        TestValue::Array(vec![TestValue::Struct(parent)]),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("ContractGenerator")
                .array("generators", TestType::StrongPointer("Handler".into())),
        )
        .structure(
            TestStruct::new("Handler")
                .array("contracts", TestType::StrongPointer("Contract".into())),
        )
        .structure(
            TestStruct::new("Contract")
                .field("id", TestType::Guid)
                .field("debugName", TestType::String)
                .array("subContracts", TestType::StrongPointer("Contract".into())),
        )
        .record(
            TestRecord::new(
                1,
                "ContractGenerator",
                "ContractGenerator.Root",
                "libs/foundry/records/contracts/contractgenerator/root.xml",
            )
            .value(
                "generators",
                TestValue::Array(vec![TestValue::Struct(handler)]),
            ),
        )
        .build()
}
