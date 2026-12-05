// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::shops::{ShopInventoryDefinition, ShopInventorySelection};
use p4kx_extraction::Archive;
use serde::{Deserialize, Serialize};

use crate::real_archive_catalog_table_parity::{self as parity, TestResult};
use crate::{real_archive_marker_sequence, real_archive_verification};

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct PathClaim {
    build: [String; 4],
    path: String,
    rows: usize,
    marker_sha256: String,
}

fn normalized(row: &ShopInventoryDefinition) -> TestResult<&str> {
    row.identity()
        .normalized_path()
        .value()
        .map(String::as_str)
        .ok_or_else(|| "missing physical inventory path".into())
}

fn read(archive: &Archive, path: &str) -> TestResult<PathClaim> {
    let selected = super::read_inventories(archive, ShopInventorySelection::ArchivePath(path))?;
    let build = selected.build.as_ref().ok_or("missing Shop Build")?;
    if selected.rows.is_empty() {
        return Err("the selected inventory path must have physical members".into());
    }
    Ok(PathClaim {
        build: real_archive_marker_sequence::identity(build).map(str::to_owned),
        path: path.to_owned(),
        rows: selected.rows.len(),
        marker_sha256: parity::marker_digest(&selected.rows)?,
    })
}

/// Checks all members of a normalized path, an individual Entry and an absent path.
pub(super) fn compare(
    archive: &Archive,
    rows: &[ShopInventoryDefinition],
) -> TestResult<PathClaim> {
    let first = rows.first().ok_or("expected an inventory")?;
    let path = normalized(first)?;
    let absent = format!("{path}.p4kx-missing.json");
    let mut expected = Vec::new();
    for row in rows {
        let name = normalized(row)?;
        if name == absent {
            return Err("negative inventory path occurs in the complete list".into());
        }
        if name == path {
            expected.push(row);
        }
    }
    let alias = path.replace('\\', "/").to_ascii_uppercase();
    let claim = read(archive, &alias)?;
    let digest = parity::marker_digest(&expected)?;
    if claim.rows != expected.len() || claim.marker_sha256 != digest {
        return Err("inventory alias changed physical membership, order or marker rows".into());
    }
    let index = ShopInventorySelection::EntryIndex(first.identity().entry_index());
    let exact = super::read_inventories(archive, index)?;
    if parity::wire_row(&exact.rows)? != parity::wire_row(&[first])? {
        return Err("physical Shop inventory lookup differs from the complete list".into());
    }
    if !super::read_inventories(archive, ShopInventorySelection::ArchivePath(&absent))?
        .rows
        .is_empty()
    {
        return Err("unexpected row for a missing inventory path".into());
    }
    Ok(claim)
}

fn verify(archive: &Archive, expected: &PathClaim) -> TestResult {
    let observed = read(archive, &expected.path)?;
    if &observed != expected {
        return Err("inventory Build, member count or ordered marker digest differs".into());
    }
    real_archive_verification::print_line(&format!("shopPathVerified={}", observed.marker_sha256));
    Ok(())
}

#[test]
#[ignore = "installed Archive and the inventory path from the same Build's complete comparison"]
fn installed_shop_inventory_path_cold_query() -> TestResult {
    let expected = serde_json::from_str(&env::var("P4KX_SHOP_PATH_EXPECTED")?)?;
    super::with_archive(|archive| verify(archive, &expected))
}

/// Exercises a duplicate path and rejects a changed member count.
pub(super) fn check_fixture(archive: &Archive, rows: &[ShopInventoryDefinition]) -> TestResult {
    let encoded = serde_json::to_vec(&compare(archive, rows)?)?;
    let mut claim: PathClaim = serde_json::from_slice(&encoded)?;
    verify(archive, &claim)?;
    claim.rows += 1;
    assert!(
        verify(archive, &claim).is_err(),
        "an omitted physical alias must fail"
    );
    Ok(())
}
