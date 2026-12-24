// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_archive::Archive;
use schemars::JsonSchema;
use serde::Serialize;

use crate::{
    ArchiveLayoutInfo, ArchiveLayoutOriginError, ArchiveLayoutOrigins, Assessment, EvidenceMode,
    ProvenanceMode,
};

#[path = "archive_summary_origins.rs"]
mod origins;

/// Cached layout and admitted Entry totals for one Archive view.
#[derive(Debug, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct ArchiveSummary {
    /// Cached source layout without lazy metadata or payload validation.
    pub metadata: ArchiveLayoutInfo,
    /// The number of admitted Entries.
    pub entry_count: usize,
    /// The number of admitted Entries read as encrypted.
    pub encrypted_count: usize,
    /// The reported directory defect and recovery count.
    pub issue_count: usize,
    /// The sum of declared stored Entry sizes, saturating at `u64::MAX`.
    pub compressed_size: u64,
    /// The sum of declared decoded Entry sizes, saturating at `u64::MAX`.
    pub size: u64,
}

impl ArchiveSummary {
    /// Summarizes the cached Archive layout and admitted directory without reading payloads.
    #[must_use]
    pub fn of(archive: &Archive) -> Self {
        let entries = archive.entries();
        let mut summary = Self {
            metadata: ArchiveLayoutInfo::of(archive.metadata()),
            entry_count: entries.len(),
            encrypted_count: 0,
            issue_count: archive.issue_count(),
            compressed_size: 0,
            size: 0,
        };
        for entry in entries {
            summary.encrypted_count += usize::from(entry.is_encrypted());
            summary.compressed_size = summary
                .compressed_size
                .saturating_add(entry.compressed_size());
            summary.size = summary.size.saturating_add(entry.uncompressed_size());
        }
        summary
    }

    /// Projects the summary and known original sources under the given result JSON Pointer.
    ///
    /// # Errors
    /// Returns an error if source evidence or a field address cannot be represented.
    pub fn project_with_origins(
        archive: &Archive,
        address: &str,
    ) -> Result<(Self, ArchiveLayoutOrigins), ArchiveLayoutOriginError> {
        Self::project_with_provenance(archive, address, ProvenanceMode::Full)
    }

    /// Projects summary fields using only the requested level of source detail.
    ///
    /// # Errors
    /// Returns an error if source evidence or a field address cannot be represented.
    pub fn project_with_provenance(
        archive: &Archive,
        address: &str,
        mode: ProvenanceMode,
    ) -> Result<(Self, ArchiveLayoutOrigins), ArchiveLayoutOriginError> {
        Self::project(archive, address, 0, mode)
    }

    /// Projects the root summary and origins for up to `issue_limit` listed issue rows.
    ///
    /// # Errors
    /// Returns an error if source evidence or a field address cannot be represented.
    pub fn project_with_issue_origins(
        archive: &Archive,
        address: &str,
        issue_limit: usize,
    ) -> Result<(Self, ArchiveLayoutOrigins), ArchiveLayoutOriginError> {
        Self::project(archive, address, issue_limit, ProvenanceMode::Full)
    }

    /// Projects directory facts and optionally attributes summary fields and listed issues.
    /// The issue limit applies only to evidence for individual directory defects.
    ///
    /// # Errors
    /// Returns an error if requested origins cannot be represented.
    pub fn project_with_evidence(
        archive: &Archive,
        address: &str,
        issue_limit: usize,
        evidence: EvidenceMode,
        mode: ProvenanceMode,
    ) -> Result<(Self, Assessment<ArchiveLayoutOrigins>), ArchiveLayoutOriginError> {
        let summary = Self::of(archive);
        let origins =
            evidence.assess(|| origins::capture(archive, &summary, address, issue_limit, mode))?;
        Ok((summary, origins))
    }

    fn project(
        archive: &Archive,
        address: &str,
        issue_limit: usize,
        mode: ProvenanceMode,
    ) -> Result<(Self, ArchiveLayoutOrigins), ArchiveLayoutOriginError> {
        let summary = Self::of(archive);
        let origins = origins::capture(archive, &summary, address, issue_limit, mode)?;
        Ok((summary, origins))
    }
}
