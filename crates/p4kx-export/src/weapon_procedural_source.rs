// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub(in crate::catalog_v3) use crate::catalog_v3::authored_fields::complete_array_state;
use crate::catalog_v3::interaction_source::RecordLink;

/// Returns the physical Record index of a resolved Reference with compatible declaration.
pub(in crate::catalog_v3) fn linked_record_index(link: &RecordLink<'_>) -> Option<u32> {
    link.value()?.resolved_index()
}
