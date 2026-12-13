// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::catalog_queries::game_modes;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordSelection, with_board_candidates,
};
use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestStruct};
use serde_json::Value;

type TestResult = Result<(), Box<dyn Error>>;

fn fixture() -> Result<(tempfile::TempDir, std::path::PathBuf), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Fixture"))
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .write_to(&path)?;
    Ok((dir, path))
}

#[test]
fn ship_facilities_cli_matches_the_sdk_for_an_absent_root() -> TestResult {
    use p4kx_export::catalog_queries::equipment::read_ship_facility_placements;

    let (_dir, path) = fixture()?;
    let archive = Archive::open(&path)?;
    let expected = read_ship_facility_placements(&archive, 0, None)?;
    assert!(!expected.is_complete());
    let output = p4kx_testkit::p4kx()?
        .args(["catalog", "ship-facilities"])
        .arg(&path)
        .args(["--record-index", "0", "--json"])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout)?,
        serde_json::to_value(expected)?
    );
    Ok(())
}

#[test]
fn board_candidates_cli_matches_the_sdk_response() -> TestResult {
    let (_dir, path) = fixture()?;
    let archive = Archive::open(&path)?;
    let expected = with_board_candidates(
        &archive,
        CatalogRecordSelection::RecordIndex(0),
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
        |snapshot| serde_json::to_value(snapshot),
    )??;
    let output = p4kx_testkit::p4kx()?
        .args(["catalog", "board-candidates"])
        .arg(&path)
        .args(["--record-index", "0", "--language", "en", "--json"])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::str::from_utf8(&output.stdout)?.lines().count(),
        1,
        "compact response"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout)?,
        expected,
        "one shared wire contract"
    );
    Ok(())
}

#[test]
fn board_candidates_reject_full_provenance_before_opening_an_archive() -> TestResult {
    let output = p4kx_testkit::p4kx()?
        .args([
            "catalog",
            "board-candidates",
            "absent.p4k",
            "--provenance",
            "full",
        ])
        .output()?;
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(output.stdout, [] as [u8; 0]);
    assert!(std::str::from_utf8(&output.stderr)?.contains("markers-only"));
    Ok(())
}

#[test]
fn spawn_loadout_presets_cli_matches_the_sdk_response() -> TestResult {
    let (_dir, path) = fixture()?;
    let archive = Archive::open(&path)?;
    let expected = game_modes::with_spawn_loadout_presets(
        &archive,
        CatalogRecordSelection::RecordIndex(0),
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
        |snapshot| serde_json::to_value(snapshot),
    )??;
    let output = p4kx_testkit::p4kx()?
        .args(["catalog", "spawn-loadout-presets"])
        .arg(&path)
        .args(["--record-index", "0", "--language", "en", "--json"])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::str::from_utf8(&output.stdout)?.lines().count(),
        1,
        "compact spawn preset response"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout)?,
        expected,
        "CLI and SDK share the spawn preset wire contract"
    );
    Ok(())
}
