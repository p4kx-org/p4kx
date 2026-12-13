// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Filter};
use p4kx_testkit::{test_key, write_build_manifest};

use super::{TestResult, verify};
use crate::commodity_v3_fixture::{self as source, DcbOrigin};

#[expect(
    dead_code,
    reason = "The source replay uses the linked action recoil definition fixture."
)]
#[path = "../it/catalog_weapon_operating_fixture.rs"]
mod fixture;

#[test]
fn recoil_marker_query_joins_original_action_and_target_sources() -> TestResult {
    let (directory, _) = source::open(&fixture::database(), DcbOrigin::Encrypted)?;
    write_build_manifest(
        directory.path(),
        "fixture",
        "1.2.3",
        "456",
        "recoil-witness",
    )?;
    let archive = Archive::open_with_key(directory.path().join("fixture.p4k"), Some(test_key()))?;
    let counts = verify(&archive, &Filter::new("fixture_weapon_operating"))?;
    assert_eq!(counts.units, 1, "one physically linked recoil unit");
    assert_eq!(counts.nodes, 1, "one original recoil unit field");
    Ok(())
}
