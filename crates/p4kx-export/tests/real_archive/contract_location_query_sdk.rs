// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

use p4kx_export::catalog_queries::contract_locations::{
    ContractLocationSelection, ContractLocationSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogGuid, CatalogLanguageSelection, CatalogQuerySession, LocationCount, LocationQuery,
    ParsedCatalogQueries,
};
use p4kx_extraction::{
    Archive, ArchiveWatch, DataForgeEntry, Field, Guid, RecordTree, SourceEncryption, StructValue,
    TreeBuilder, Value,
};
use p4kx_testkit::{real_archive_key, real_archive_path};

use crate::real_archive_verification::TestResult;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn contract_location_queries_match_installed_physical_values() -> TestResult {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let watch = ArchiveWatch::new(&archive);
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let index = std::env::var("P4KX_CONTRACT_LOCATION_OWNER")
        .ok()
        .map(|value| value.parse::<u32>())
        .transpose()?;
    let encrypted = match entry.origin().encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => None,
    };
    let mut families = BTreeSet::from([
        "ContractGenerator",
        "ContractTemplate",
        "MissionBrokerEntry",
    ]);
    let mut checked = 0;
    for record in forge.records() {
        if index.is_some_and(|index| record.index() != index)
            || !families.contains(record.type_name()?)
        {
            continue;
        }
        watch.check()?;
        let tree = TreeBuilder::new().build(&record)?;
        let Some(guid) = check_owner(&parsed, &tree, encrypted)? else {
            continue;
        };
        writeln!(
            std::io::stderr().lock(),
            "{} owner={} path={} guid={guid}",
            record.type_name()?,
            record.index(),
            record.record_path()?
        )?;
        families.remove(record.type_name()?);
        checked += 1;
        if index.is_some() || families.is_empty() {
            break;
        }
    }
    watch.check()?;
    assert_eq!(checked, if index.is_some() { 1 } else { 3 });
    Ok(())
}

fn check_owner(
    parsed: &ParsedCatalogQueries<'_>,
    tree: &RecordTree<'_>,
    encrypted: Option<bool>,
) -> Result<Option<Guid>, Box<dyn std::error::Error>> {
    let original = original_values(tree);
    if original.is_empty() {
        return Ok(None);
    }
    let selected = ContractLocationSelection::owner(tree.record_index());
    let Some((guid, expected)) = parsed.with_contract_location_queries(
        selected,
        None,
        |result| -> Result<_, Box<dyn std::error::Error>> {
            let Some(first) = result.rows.first() else {
                return Ok(None);
            };
            compare(tree, &original, &result, encrypted)?;
            if let Some(path) = std::env::var_os("P4KX_CONTRACT_LOCATION_EXPECTED_ROWS") {
                check_published(&result.rows, &std::path::PathBuf::from(path))?;
            }
            Ok(Some((first.guid.get(), serde_json::to_value(first)?)))
        },
    )??
    else {
        return Ok(None);
    };
    parsed.with_contract_location_queries(
        ContractLocationSelection::content(tree.record_index(), guid),
        None,
        |result| -> TestResult {
            compare(tree, &original, &result, encrypted)?;
            let [only] = result.rows.as_slice() else {
                return Err("one selected content GUID".into());
            };
            assert_eq!(
                serde_json::to_value(only)?,
                expected,
                "content selection preserves the complete row"
            );
            Ok(())
        },
    )??;
    Ok(Some(guid))
}

fn original_values<'tree, 'source>(
    tree: &'tree RecordTree<'source>,
) -> BTreeMap<u64, &'tree StructValue<'source>> {
    let mut result = BTreeMap::new();
    let mut pending: Vec<_> = tree.fields().iter().rev().map(Field::value).collect();
    let mut ordinal = 0;
    while let Some(value) = pending.pop() {
        match value {
            Value::Struct(source) => {
                if matches!(
                    source.type_name(),
                    "MissionPropertyValue_Location" | "MissionPropertyValue_Locations"
                ) {
                    result.insert(ordinal, source);
                }
                pending.extend(source.fields().iter().rev().map(Field::value));
            }
            Value::Array(children) => pending.extend(children.iter().rev()),
            _ => {}
        }
        ordinal += 1;
    }
    result
}

fn compare(
    tree: &RecordTree<'_>,
    originals: &BTreeMap<u64, &StructValue<'_>>,
    result: &ContractLocationSnapshot<'_>,
    encrypted: Option<bool>,
) -> TestResult {
    assert_eq!(
        result.record_index,
        tree.record_index(),
        "same physical mission owner"
    );
    assert_eq!(
        result.owner_guid.map(CatalogGuid::get),
        Some(tree.guid()),
        "same original owner GUID"
    );
    assert!(
        !result.occurrences.is_empty(),
        "the witnessed owner has an original location property"
    );
    assert_eq!(result.source_inventory.use_count(), 0, "marker uses");
    assert_eq!(result.source_inventory.source_count(), 0, "marker sources");
    let mut observed = BTreeSet::new();
    for occurrence in &result.occurrences {
        let guid = occurrence.query_guid.value().ok_or("content GUID")?;
        let row = result
            .rows
            .iter()
            .find(|row| row.guid == *guid)
            .ok_or("normalized row")?;
        let original = originals
            .get(&occurrence.value_ordinal)
            .ok_or("original location property at this ordinal")?;
        check_fields(original, row)?;
        assert_eq!(
            occurrence.query_guid.origin().contains_encrypted_source(),
            encrypted,
            "the content selector retains its owning DataForge encryption marker"
        );
        assert!(
            occurrence.query_guid.origin().source_uses_refs().is_empty(),
            "a marker occurrence exposes no original use references"
        );
        observed.insert(guid.get().to_string());
    }
    assert_eq!(
        observed.len(),
        result.rows.len(),
        "every selected row is reached by an original occurrence"
    );
    Ok(())
}

fn check_published(rows: &[LocationQuery], path: &std::path::Path) -> TestResult {
    use std::io::{BufRead as _, BufReader};

    let mut unmatched: BTreeMap<_, _> = rows
        .iter()
        .map(|row| Ok((row.guid.get().to_string(), serde_json::to_value(row)?)))
        .collect::<serde_json::Result<_>>()?;
    for line in BufReader::new(std::fs::File::open(path)?).lines() {
        let row: serde_json::Value = serde_json::from_str(&line?)?;
        let guid = row
            .get("guid")
            .and_then(serde_json::Value::as_str)
            .ok_or("published content GUID")?;
        if let Some(actual) = unmatched.remove(guid) {
            assert_eq!(actual, row, "normalized original content {guid}");
        }
    }
    assert!(
        unmatched.is_empty(),
        "selected content absent from the reference producer"
    );
    Ok(())
}

fn check_fields(original: &StructValue<'_>, row: &LocationQuery) -> TestResult {
    assert_eq!(
        matches!(row.count, LocationCount::Many),
        original.type_name() == "MissionPropertyValue_Locations",
        "the authored property type determines location cardinality"
    );
    let conditions = match original.field("matchConditions") {
        Some(Value::Array(values)) => values
            .iter()
            .filter(|value| matches!(value, Value::Struct(_)))
            .count(),
        Some(Value::Struct(_)) => 1,
        None | Some(Value::Null) => 0,
        _ => return Err("expected original condition array".into()),
    };
    assert_eq!(
        row.conditions.len(),
        conditions,
        "conditions follow the original physical array"
    );
    let bool_field = |field| -> Result<Option<bool>, Box<dyn std::error::Error>> {
        match original.field(field) {
            Some(Value::Bool(value)) => Ok(Some(*value)),
            None | Some(Value::Null) => Ok(None),
            _ => Err("expected original boolean".into()),
        }
    };
    assert_eq!(
        row.log_error_on_search_fail,
        bool_field("logErrorOnSearchFail")?,
        "the search-failure setting retains the original optional boolean"
    );
    if matches!(row.count, LocationCount::Many) {
        assert_eq!(
            row.fail_if_min_not_found,
            bool_field("failIfMinAmountNotFound")?,
            "the minimum-count behavior follows the original plural property"
        );
    }
    Ok(())
}
