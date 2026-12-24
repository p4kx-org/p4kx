// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{EquipmentSnapshot, EquipmentValues};
use p4kx_extraction::EvidenceStatus;
use serde::Serialize;

use crate::commodity_v3_fixture::TestResult;
use crate::sdk_marker_values;

pub(crate) fn check(
    checked: &EquipmentSnapshot<'_, impl Serialize>,
    view: &EquipmentValues<'_, impl Serialize>,
) -> TestResult {
    assert!(!checked.rows().is_empty(), "selected original rows");
    assert!(
        matches!(view.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    assert_eq!(
        view.requested_languages,
        checked.requested_languages(),
        "requested locales"
    );
    assert_eq!(
        view.available_languages,
        checked.available_languages(),
        "available locales"
    );
    assert_eq!(
        view.localization_notes,
        checked.localization_notes(),
        "locale diagnostics"
    );
    let coverage = checked.coverage();
    assert_eq!(
        view.selection.unreadable_headers, coverage.unreadable_headers,
        "physical headers"
    );
    assert_eq!(
        view.selection.unreadable_bodies, coverage.unreadable_bodies,
        "physical bodies"
    );
    assert_eq!(
        view.selection.skipped_leftovers, coverage.skipped_leftovers,
        "leftover count"
    );
    sdk_marker_values::check(checked.rows(), &view.rows)?;
    sdk_marker_values::check(checked.public_names(), &view.public_names)?;
    sdk_marker_values::check(checked.game_texts(), &view.game_texts)
}
