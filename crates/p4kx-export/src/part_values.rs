// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Unassessed values from one selected physical part.

use std::borrow::Cow;
use std::collections::BTreeMap;

use p4kx_extraction::EvidenceStatus;

use super::PartIndexEntry;
use crate::catalog_queries::{DatasetAvailability, PublicNameRef, ValueSelection};

/// Public name without evidence of source attribution or translation coverage.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PartNameValue<'read> {
    /// Canonical public name identifier.
    pub id: Cow<'read, PublicNameRef>,
    /// Original locale token, including empty and placeholder keys.
    pub key: &'read str,
    /// Languages present in the input. Missing translations have no text.
    pub translations: BTreeMap<&'read str, Option<PartTextValue<'read>>>,
}

/// Both text forms for one available name translation.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PartTextValue<'read> {
    /// Decoded source text.
    pub source_text: &'read str,
    /// Text formatted for display.
    pub display_text: Cow<'read, str>,
}

/// Part fields and translations without an assessment of origins or completeness.
pub type PartValue<'read> = PartIndexEntry<'read, PartNameValue<'read>>;

/// Delivery and selection diagnostics without field or dependency assessments.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
#[must_use]
pub struct PartValueSummary {
    /// Availability of the physical item family.
    pub availability: DatasetAvailability,
    /// Readable physical owners delivered, one row each.
    pub owner_count: usize,
    /// Diagnostics from physical record selection only.
    pub selection: ValueSelection,
    /// Requested physical indices absent from this Build.
    pub missing_record_indices: Vec<u32>,
    /// Field and translation assessments are skipped even when no part matches.
    pub evidence: EvidenceStatus,
}
