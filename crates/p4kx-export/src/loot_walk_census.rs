// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, ProvenanceMode, SourceEvidenceError, SourceUse, SourceUses};

pub(super) struct LinkCensus<'a> {
    sources: &'a SourceUses,
    evidence: Evidence,
}

enum Evidence {
    Markers(FieldOrigin),
    Full(Vec<SourceUse>),
}

impl<'a> LinkCensus<'a> {
    pub(super) fn new(sources: &'a SourceUses, directory: Option<&SourceUse>) -> Self {
        let first = directory.map_or(&[][..], std::slice::from_ref);
        let evidence = if sources.provenance_mode() == ProvenanceMode::MarkersOnly {
            Evidence::Markers(sources.origin(first, true))
        } else {
            Evidence::Full(first.to_vec())
        };
        Self { sources, evidence }
    }

    pub(super) fn include(&mut self, uses: Vec<SourceUse>) -> Result<(), SourceEvidenceError> {
        match &mut self.evidence {
            Evidence::Markers(marker) => {
                let next = self.sources.origin(&uses, true);
                *marker = self.sources.origin_with_origins([&*marker, &next], true)?;
            }
            Evidence::Full(all) => all.extend(uses),
        }
        Ok(())
    }

    pub(super) fn finish(self, complete: bool) -> Result<FieldOrigin, SourceEvidenceError> {
        match self.evidence {
            Evidence::Markers(marker) => self.sources.origin_with_origins([&marker], complete),
            Evidence::Full(mut uses) => {
                uses.sort_unstable_by(|left, right| left.reference().cmp(right.reference()));
                uses.dedup_by(|left, right| left.reference() == right.reference());
                Ok(self.sources.origin(&uses, complete))
            }
        }
    }
}
