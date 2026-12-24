// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Explicit opt-in for values without field origins or dependency assessments.

use super::{CatalogRecordCoverage, ParsedCatalogQueries};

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

/// Record selection diagnostics independent of any assessment of projected fields.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ValueSelection {
    /// Physical indices whose headers could not be classified.
    pub unreadable_headers: Vec<u32>,
    /// Selected physical indices with unreadable bodies.
    pub unreadable_bodies: Vec<u32>,
    /// Development leftovers excluded by catalog policy.
    pub skipped_leftovers: usize,
}

impl ValueSelection {
    pub(super) fn physical(selection: CatalogRecordCoverage) -> Self {
        Self {
            unreadable_headers: selection.unreadable_headers,
            unreadable_bodies: selection.unreadable_bodies,
            skipped_leftovers: selection.skipped_leftovers,
        }
    }
}
