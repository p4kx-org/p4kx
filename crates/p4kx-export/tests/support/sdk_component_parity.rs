// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{ComponentValues, EquipmentSnapshot};
use p4kx_extraction::EvidenceStatus;
use serde::Serialize;

use crate::sdk_marker_values as markers;

pub(super) fn check(
    checked: &EquipmentSnapshot<'_, impl Serialize>,
    values: &ComponentValues<'_, impl Serialize>,
) -> Result<(), Box<dyn std::error::Error>> {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "values-only reads must not claim evidence"
    );
    assert_eq!(values.build, checked.build(), "Archive build");
    markers::check(checked.rows(), &values.rows)?;
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability())?,
        "declaration"
    );
    let coverage = checked.coverage();
    assert_eq!(
        values.selection.unreadable_headers, coverage.unreadable_headers,
        "headers"
    );
    assert_eq!(
        values.selection.unreadable_bodies, coverage.unreadable_bodies,
        "bodies"
    );
    assert_eq!(
        values.selection.skipped_leftovers, coverage.skipped_leftovers,
        "leftovers"
    );
    Ok(())
}
