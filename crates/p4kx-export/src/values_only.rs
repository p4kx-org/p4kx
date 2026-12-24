// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Explicit opt-in for values without field origins or dependency assessments.

use super::ParsedCatalogQueries;

/// A borrowed query view that skips optional evidence for each call.
///
/// Results cannot establish complete dependencies or unencrypted inputs.
#[must_use]
pub struct ValuesOnly<'query, 'session> {
    pub(super) parsed: &'query ParsedCatalogQueries<'session>,
}

impl<'session> ParsedCatalogQueries<'session> {
    /// Borrows a values-only view without changing other reads on this session.
    pub const fn values_only(&self) -> ValuesOnly<'_, 'session> {
        ValuesOnly { parsed: self }
    }
}
