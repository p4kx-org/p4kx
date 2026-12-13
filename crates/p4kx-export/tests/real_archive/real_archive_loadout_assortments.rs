// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::equipment::LoadoutAssortmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{
    Archive, ArchiveWatch, DataForge, DataForgeEntry, Field, RecordTree, SourceEncryption,
    TreeBuilder, Value as Original,
};
use p4kx_testkit::{DataForgeBuilder, real_archive_key, real_archive_path};
use serde_json::Value;

use crate::authored_definition_witness::field;
use crate::original_item_arena;
use crate::real_archive_inventory_interactions::original_arena as arena;
use crate::real_archive_verification;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_loadout_assortments_match_original_groups_and_alternatives() -> TestResult {
    let path = real_archive_path().map_err(|_| "configured Archive path")?;
    let key = real_archive_key().map_err(|_| "configured Archive key")?;
    let archive = Archive::open_with_key(path, Some(key))?;
    let watch = ArchiveWatch::new(&archive);
    let build = archive
        .build()
        .ok_or("the configured Archive needs its original Build manifest")?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let encrypted = match entry.origin().encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => None,
    };
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_loadout_assortments(CatalogRecordSelection::All, None, |snapshot| {
        assert_eq!(snapshot.build.as_ref(), Some(build), "same installed Build");
        verify_snapshot(&forge, &watch, &snapshot, encrypted)
    })??;
    watch.check()?;
    Ok(())
}

fn verify_snapshot(
    forge: &DataForge<'_>,
    watch: &ArchiveWatch,
    snapshot: &LoadoutAssortmentSnapshot<'_>,
    encrypted: Option<bool>,
) -> TestResult {
    verify_coverage(snapshot);
    let expected = original_indices(forge, watch)?;
    assert!(
        !expected.is_empty(),
        "at least one original assortment declaration"
    );
    let mut actual = BTreeSet::new();
    let mut trees = TreeBuilder::new();
    for row in &snapshot.rows {
        watch.poll()?;
        let index = *row
            .source
            .record_index()
            .value()
            .ok_or("physical assortment index")?;
        assert!(actual.insert(index), "one output per physical Record");
        let record = forge.record(index).ok_or("original physical assortment")?;
        assert_eq!(
            row.source.guid().value(),
            Some(&record.guid()),
            "original Record GUID"
        );
        let tree = trees.build(&record)?;
        verify_record(
            &tree,
            &crate::real_archive_catalog_table_parity::wire_row(row)?,
            encrypted,
        )
        .map_err(|error| format!("physical Record {index}: {error}"))?;
    }
    assert_eq!(
        actual, expected,
        "all original assortment Records are covered"
    );
    real_archive_verification::print_line(&format!(
        "loadout assortments: {} original Records and all ordered branches matched",
        actual.len()
    ));
    Ok(())
}

fn verify_coverage(snapshot: &LoadoutAssortmentSnapshot<'_>) {
    assert!(
        snapshot.coverage.unreadable_headers.is_empty(),
        "all original assortment headers must be readable"
    );
    assert!(
        snapshot.coverage.unreadable_bodies.is_empty(),
        "all original assortment bodies must be readable"
    );
    assert!(
        snapshot.coverage.incomplete_fields.is_empty(),
        "all original assortment fields must have complete scoped coverage"
    );
}

fn original_indices(forge: &DataForge<'_>, watch: &ArchiveWatch) -> TestResult<BTreeSet<u32>> {
    let mut selected = BTreeSet::new();
    for record in forge.records() {
        watch.poll()?;
        if record.type_name()? == "SLoadoutAssortment" {
            selected.insert(record.index());
        }
    }
    Ok(selected)
}

fn verify_array<'source>(
    source: Option<&Original<'source>>,
    row: &Value,
    verify: impl Fn(Option<&Original<'source>>, &Value) -> TestResult,
) -> TestResult {
    let Some(Original::Array(elements)) = source else {
        return verify_state(source, row);
    };
    let output = crate::catalog_v3_consumer::source_values::marker_source_value(row)?
        .and_then(Value::as_array)
        .ok_or("original array payload")?;
    assert_eq!(elements.len(), output.len(), "every original array slot");
    for (ordinal, (element, output)) in elements.iter().zip(output).enumerate() {
        verify(Some(element), output).map_err(|error| format!("[{ordinal}]: {error}"))?;
    }
    Ok(())
}

fn verify_state(source: Option<&Original<'_>>, row: &Value) -> TestResult {
    let state = match source {
        None => "absent",
        Some(Original::Null) => "null",
        Some(Original::Error(_)) => "unreadable",
        Some(_) => "invalid",
    };
    arena::state(row, state)
}

fn verify_record(tree: &RecordTree<'_>, row: &Value, encrypted: Option<bool>) -> TestResult {
    assert_eq!(
        tree.type_name(),
        "SLoadoutAssortment",
        "original owning Record type"
    );
    verify_unit(
        tree.field("Requirement"),
        field(row, "requirement")?,
        encrypted,
    )?;
    verify_array(
        tree.field("GroupedLoadouts"),
        field(row, "groupedLoadouts")?,
        |source, row| verify_group(source, row, encrypted),
    )
    .map_err(|error| format!("GroupedLoadouts{error}"))?;
    verify_remaining(
        tree.fields(),
        row,
        &["Requirement", "GroupedLoadouts"],
        encrypted,
    )
}

fn verify_group(source: Option<&Original<'_>>, row: &Value, encrypted: Option<bool>) -> TestResult {
    let Some(Original::Struct(group)) = source else {
        return verify_state(source, row);
    };
    assert_eq!(group.type_name(), "SGroupedLoadouts", "original group type");
    let row = arena::present(row, encrypted)?;
    let label = field(row, "group")?;
    if let Some(Original::Enum(original)) = group.field("Group") {
        arena::equivalent(label, *original, encrypted)?;
    } else {
        verify_state(group.field("Group"), label)?;
    }
    verify_unit(
        group.field("Requirement"),
        field(row, "requirement")?,
        encrypted,
    )?;
    verify_array(
        group.field("Loadouts"),
        field(row, "loadouts")?,
        |source, row| verify_unit(source, row, encrypted),
    )
    .map_err(|error| format!("Loadouts{error}"))?;
    verify_remaining(
        group.fields(),
        row,
        &["Group", "Requirement", "Loadouts"],
        encrypted,
    )
}

fn verify_unit(source: Option<&Original<'_>>, row: &Value, encrypted: Option<bool>) -> TestResult {
    let Some(Original::Struct(original)) = source else {
        return verify_state(source, row);
    };
    let row = arena::present(row, encrypted)?;
    arena::verify_members(original, row, &[], encrypted)
        .map_err(|error| format!("{}: {error}", original.type_name()))?;
    Ok(())
}

fn verify_remaining(
    fields: &[Field<'_>],
    row: &Value,
    consumed: &[&str],
    encrypted: Option<bool>,
) -> TestResult {
    let mut consumed = consumed.to_vec();
    let remaining = fields.iter().filter(|field| {
        let Some(index) = consumed.iter().position(|name| *name == field.name()) else {
            return true;
        };
        consumed.swap_remove(index);
        false
    });
    original_item_arena::compare_markers(remaining, field(row, "authoredFields")?, encrypted)?;
    Ok(())
}

#[test]
fn original_assortment_oracle_rejects_changed_group_and_alternative_order() -> TestResult {
    use p4kx_testkit::{self as testkit, DataForgeBuilder, TestLoadout};
    let database = testkit::entity_schema(DataForgeBuilder::new().version(8)).record(
        testkit::assortment_record(
            0x1048,
            "FixtureAssortment",
            &[(
                "Body",
                vec![
                    TestLoadout::Manual(Vec::new()),
                    TestLoadout::Xml("fixture.xml".to_owned()),
                ],
            )],
        ),
    );
    let (_folder, archive) = crate::commodity_v3_fixture::open(
        &database,
        crate::commodity_v3_fixture::DcbOrigin::Plain,
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let tree = forge.record(0).ok_or("fixture original Record")?.tree()?;
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_loadout_assortments(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let row = snapshot.rows.first().ok_or("fixture canonical row")?;
            let mut changed = serde_json::to_value(row)?;
            verify_record(&tree, &changed, Some(false))?;
            let group = changed
                .pointer_mut("/groupedLoadouts/value/0/value/group/value")
                .ok_or("fixture group label")?;
            *group = Value::from("Other");
            assert!(
                verify_record(&tree, &changed, Some(false)).is_err(),
                "changed original label rejected"
            );
            let mut reordered = serde_json::to_value(row)?;
            reordered
                .pointer_mut("/groupedLoadouts/value/0/value/loadouts/value")
                .and_then(Value::as_array_mut)
                .ok_or("fixture alternative array")?
                .swap(0, 1);
            assert!(
                verify_record(&tree, &reordered, Some(false)).is_err(),
                "changed original slot order rejected"
            );
            Ok(())
        },
    )??;
    Ok(())
}

#[test]
fn original_assortment_oracle_preserves_single_precision_wire_values() -> TestResult {
    let (_folder, archive) = crate::commodity_v3_fixture::open(
        &single_precision_fixture(),
        crate::commodity_v3_fixture::DcbOrigin::Plain,
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let watch = ArchiveWatch::new(&archive);
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_loadout_assortments(CatalogRecordSelection::All, None, |snapshot| {
        verify_snapshot(&forge, &watch, &snapshot, Some(false))
    })??;
    Ok(())
}

fn single_precision_fixture() -> DataForgeBuilder {
    use p4kx_testkit::{
        self as testkit, TestInstance, TestRecord, TestStruct, TestType, TestValue,
    };
    let alternative =
        TestInstance::new("FixtureFloatLoadout").value("factor", TestValue::Single(0.7));
    let group = TestInstance::new("SGroupedLoadouts")
        .value("Group", TestValue::text("Body"))
        .value(
            "Loadouts",
            TestValue::Array(vec![TestValue::Struct(alternative)]),
        );
    testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new("FixtureFloatLoadout")
                .parent("SItemPortLoadoutBaseParams")
                .field("factor", TestType::Single),
        )
        .record(
            TestRecord::new(
                0x1048,
                "SLoadoutAssortment",
                "SLoadoutAssortment.FixtureFloat",
                "libs/foundry/records/loadoutkits/fixture_float.xml",
            )
            .value(
                "GroupedLoadouts",
                TestValue::Array(vec![TestValue::Struct(group)]),
            ),
        )
}
