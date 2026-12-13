// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry, RecordTree, TreeBuilder};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::{Value, json};

use super::relationships::{self, Counts};
use super::{TestResult, record_index, verify_factions};

#[expect(
    dead_code,
    reason = "the oracle needs only the complete shared Faction fixture"
)]
#[path = "../it/catalog_faction_fixture.rs"]
mod fixture;

fn with_verified_security(
    check: impl FnOnce(&RecordTree<'_>, &mut Value) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            fixture::complete().build(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let mut rows = session.with_factions(CatalogRecordSelection::All, None, |snapshot| {
        snapshot
            .rows()
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
    })??;
    let counts = verify_factions(&forge, &rows)?.relationships;
    assert_eq!(
        counts.allies, 3,
        "the repeated and dangling allies each count"
    );
    assert_eq!(counts.enemies, 1, "the outside-folder enemy is retained");
    assert_eq!(
        counts.overrides, 2,
        "both original override positions are checked"
    );
    assert_eq!(counts.reputations, 1, "one resolved reputation");
    assert_eq!(counts.dangling_reputations, 1, "one dangling reputation");
    let row = rows.first_mut().ok_or("security Faction row")?;
    let record = forge
        .record(record_index(row)?)
        .ok_or("security Faction source")?;
    let original = TreeBuilder::new().build(&record)?;
    check(&original, row)
}

#[test]
fn ordered_faction_slots_reject_swaps_and_omissions() -> TestResult {
    with_verified_security(|original, row| {
        for path in [
            "/alliedFactions/value",
            "/friendlyFireBehaviorOverrides/value",
        ] {
            swap_first_two(row, path)?;
            assert!(
                relationships::verify(row, original, &mut Counts::default()).is_err(),
                "must reject reordered {path}"
            );
            swap_first_two(row, path)?;
        }
        reject_change(original, row, "/enemyFactions/value", json!([]))?;
        reject_change(
            original,
            row,
            "/alliedFactions/value/1/value/status",
            json!("present"),
        )
    })
}

#[test]
fn faction_rules_reject_changed_overrides_and_reputation_targets() -> TestResult {
    with_verified_security(|original, row| {
        for (field, value) in [
            ("reactionType", json!("FixturePassive")),
            ("shouldAllowFriendlyFire", json!(true)),
        ] {
            let path = format!("/friendlyFireBehaviorOverrides/value/0/value/{field}/value");
            reject_change(original, row, &path, value)?;
        }
        for (field, value) in [
            ("guid", json!("00000000-0000-0000-0000-000000000000")),
            ("targetRecordIndex", json!(u32::MAX)),
            ("recordPath", json!("another/record")),
            ("targetType", json!("Faction")),
        ] {
            let path = format!("/factionReputationRef/value/{field}/value");
            reject_change(original, row, &path, value)?;
        }
        Ok(())
    })
}

fn swap_first_two(row: &mut Value, path: &str) -> TestResult {
    let slots = row
        .pointer_mut(path)
        .and_then(Value::as_array_mut)
        .ok_or("ordered Faction slots")?;
    let [first, second, ..] = slots.as_mut_slice() else {
        return Err("expected two distinct Faction slots".into());
    };
    assert_ne!(first, second, "the permutation must change {path}");
    std::mem::swap(first, second);
    Ok(())
}

fn reject_change(
    original: &RecordTree<'_>,
    row: &mut Value,
    path: &str,
    replacement: Value,
) -> TestResult {
    let field = row.pointer_mut(path).ok_or("security Faction field")?;
    assert_ne!(*field, replacement, "the mutation must change {path}");
    let saved = std::mem::replace(field, replacement);
    assert!(
        relationships::verify(row, original, &mut Counts::default()).is_err(),
        "must reject changed {path}"
    );
    *row.pointer_mut(path).ok_or("mutated Faction field")? = saved;
    Ok(())
}
