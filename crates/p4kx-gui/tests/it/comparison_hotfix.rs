// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui_kittest::kittest::Queryable;
use p4kx_gui::Language;

use super::compared;
use crate::comparing::{TestResult, pair};

#[test]
fn comparison_distinguishes_hotfixes_with_identical_version_and_change() -> TestResult {
    let pair = pair()?;
    for (channel, id) in [("LIVE", "aabbccdd-1111"), ("PTU", "bbccddee-2222")] {
        p4kx_testkit::write_build_manifest(
            &pair.dir.path().join(channel),
            "fixture",
            "5.0.0",
            "42",
            id,
        )?;
    }
    let harness = compared(&pair, Language::BritishEnglish)?;
    assert!(
        harness
            .query_by_label("Old LIVE · Build 5.0.0 [aabbccdd] New PTU · Build 5.0.0 [bbccddee]")
            .is_some(),
        "the summary identifies both builds by their manifest prefix"
    );
    Ok(())
}
