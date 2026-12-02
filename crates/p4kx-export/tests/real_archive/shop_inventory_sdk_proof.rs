// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io::Read as _;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::shops::{
    ExportEntryCounts, ShopInventoryDocument, ShopInventorySelection, ShopInventorySnapshot,
    ShopInventoryToken, read_shop_inventories,
};
use p4kx_extraction::{Archive, ArchiveWatch, ObservedEntry, SourceEncryption};
use p4kx_testkit::{real_archive_b_path, real_archive_key, real_archive_path};
use serde_json::value::RawValue;

use super::{NUMBER_FIELDS, TestResult, inventory};
use crate::real_archive_catalog_table_parity::require_marker_inventory;
use crate::real_archive_verification;

type Object<'source> = BTreeMap<&'source str, &'source RawValue>;

struct Number<'source> {
    layout: &'static str,
    line: usize,
    field: &'static str,
    token: &'source RawValue,
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and P4KX_DATA_P4K_B and pass --ignored"]
fn selective_shop_inventories_match_an_original_inventory_and_missing_index() -> TestResult {
    let first = real_archive_path()?;
    let second = real_archive_b_path().ok_or("second installed Archive in P4KX_DATA_P4K_B")?;
    let key = real_archive_key().map_err(|_| "configured Archive key")?;
    for (sample, path) in [(1, first), (2, second)] {
        let archive =
            Archive::open_with_key(path, Some(key.clone())).map_err(|_| "open input Archive")?;
        let watch = ArchiveWatch::new(&archive);
        watch.check()?;
        let (entry, bytes) = original(&archive)?;
        let count = check_inventory(&archive, entry, &bytes)?;
        check_missing(&archive)?;
        watch.check()?;
        real_archive_verification::print_line(&format!(
            "Shop inventory SDK marker witness {sample}: one physical inventory, {count} exact authored numeric cells, one missing index"
        ));
    }
    Ok(())
}

fn original(archive: &Archive) -> TestResult<(ObservedEntry<'_>, Vec<u8>)> {
    let mut candidates: Vec<_> = archive
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.uncompressed_size() > 0 && inventory(entry.path()))
        .collect();
    candidates.sort_unstable_by_key(|(index, entry)| (entry.uncompressed_size(), *index));
    for (_, entry) in candidates {
        let Ok(reader) = archive.open_entry_verified(entry) else {
            continue;
        };
        let mut bytes = Vec::new();
        if reader.reject_overlong().read_to_end(&mut bytes).is_ok() && !numbers(&bytes).is_empty() {
            let original = archive
                .observed_entry(entry)
                .ok_or("physical inventory Entry")?;
            return Ok((original, bytes));
        }
    }
    Err("original Shop inventory with verified bytes and authored numeric cells".into())
}

fn numbers(bytes: &[u8]) -> Vec<Number<'_>> {
    let Ok(root) = serde_json::from_slice::<Object<'_>>(bytes) else {
        return Vec::new();
    };
    let collection = root
        .get("Collection")
        .and_then(|value| serde_json::from_str::<Object<'_>>(value.get()).ok());
    let mut result = Vec::new();
    for (layout, inventory) in [
        ("/inventory/value", root.get("Inventory")),
        (
            "/collection/value/inventory/value",
            collection
                .as_ref()
                .and_then(|fields| fields.get("Inventory")),
        ),
    ] {
        let Some(lines) =
            inventory.and_then(|value| serde_json::from_str::<Vec<&RawValue>>(value.get()).ok())
        else {
            continue;
        };
        for (line, value) in lines.into_iter().enumerate() {
            if let Ok(fields) = serde_json::from_str::<Object<'_>>(value.get()) {
                for (field, authored) in NUMBER_FIELDS {
                    if let Some(token) = fields.get(authored)
                        && matches!(token.get().as_bytes().first(), Some(b'-' | b'0'..=b'9'))
                    {
                        result.push(Number {
                            layout,
                            line,
                            field,
                            token,
                        });
                    }
                }
            }
        }
    }
    result
}

fn check_inventory(
    archive: &Archive,
    original: ObservedEntry<'_>,
    bytes: &[u8],
) -> TestResult<usize> {
    let index = original.entry_index();
    let snapshot = read_shop_inventories(archive, ShopInventorySelection::EntryIndex(index), None)
        .map_err(|_| "direct physical inventory query")?;
    require_marker_inventory(&snapshot.source_inventory)?;
    check_build(archive, &snapshot)?;
    assert!(
        matches!(snapshot.availability, DatasetAvailability::Available),
        "the selected inventory is available"
    );
    assert_eq!(
        snapshot.coverage.entries,
        ExportEntryCounts {
            selected: 1,
            read_successful: 1,
            projected: 1,
            ..ExportEntryCounts::default()
        },
        "only the selected original inventory was read and projected"
    );
    let [row] = snapshot.rows.as_slice() else {
        return Err("one inventory for the requested physical index".into());
    };
    let identity = row.identity();
    assert_eq!(
        identity.entry_index(),
        index,
        "the row retains the requested physical Entry index"
    );
    assert_eq!(
        identity.source_path().value().map(String::as_str),
        Some(original.entry().path()),
        "the physical row retains the exact original path"
    );
    check_directory(&snapshot);
    let marker = match original.stored_encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => None,
    };
    assert_eq!(
        row.document().origin().contains_encrypted_source(),
        marker,
        "the marker follows the selected physical inventory Entry"
    );
    let body = row.document().value().ok_or("present original inventory")?;
    check_numbers(body, bytes, marker)
}

fn check_build(archive: &Archive, snapshot: &ShopInventorySnapshot) -> TestResult {
    let build = archive.build().ok_or("complete actual Build identity")?;
    assert!(
        [
            build.branch(),
            build.version(),
            build.change_number(),
            build.build_id()
        ]
        .into_iter()
        .all(|value| !value.trim().is_empty())
            && snapshot.build.as_ref() == Some(build),
        "the query retains the complete original Build identity"
    );
    Ok(())
}

fn check_numbers(
    body: &ShopInventoryDocument,
    bytes: &[u8],
    marker: Option<bool>,
) -> TestResult<usize> {
    let fields = serde_json::to_value(body.fields())?;
    let expected = numbers(bytes);
    for cell in &expected {
        let field = fields
            .pointer(cell.layout)
            .and_then(|lines| lines.get(cell.line))
            .and_then(|line| line.get("value"))
            .and_then(|line| line.get(cell.field))
            .ok_or("original inventory line and numeric field")?;
        assert_eq!(
            field["state"], "present",
            "the observed original numeric slot is present"
        );
        let index = field["value"]
            .as_str()
            .ok_or("the number's original token index")?
            .parse::<usize>()?;
        let token = body
            .source()
            .values()
            .get(index)
            .ok_or("the original numeric token")?;
        assert_eq!(
            field["containsEncryptedSource"].as_bool(),
            marker,
            "the selected inventory slot carries the physical entry marker"
        );
        assert_eq!(
            token.origin().contains_encrypted_source(),
            marker,
            "the numeric token carries the physical entry marker"
        );
        assert!(
            matches!(token.value(), Some(ShopInventoryToken::Number { token, .. }) if token == cell.token.get()),
            "the typed slot addresses the exact authored digits in its source arena"
        );
    }
    Ok(expected.len())
}

fn check_missing(archive: &Archive) -> TestResult {
    let len = u32::try_from(
        archive
            .root_directory_entry_count()
            .ok_or("admitted root directory size")?,
    )?;
    let empty = read_shop_inventories(archive, ShopInventorySelection::EntryIndex(len), None)
        .map_err(|_| "direct inventory query outside the admitted directory")?;
    require_marker_inventory(&empty.source_inventory)?;
    assert!(
        matches!(empty.availability, DatasetAvailability::Absent),
        "the admitted directory proves this index is absent"
    );
    assert!(
        empty.rows.is_empty(),
        "an out-of-range index cannot produce a row"
    );
    assert_eq!(
        empty.coverage.entries,
        ExportEntryCounts::default(),
        "there is no selected body or failed Entry read"
    );
    check_directory(&empty);
    Ok(())
}

fn check_directory(snapshot: &ShopInventorySnapshot) {
    let origin = &snapshot.coverage.directory;
    assert!(
        origin.source_set_complete(),
        "the directory observation must prove the lookup result"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "the SDK retains only the directory marker"
    );
}
