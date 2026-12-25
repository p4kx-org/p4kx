// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    FieldOrigin, ProvenanceMode, SourceUse, SourceUseRef, SourceUseRole, SourceUses,
};

use crate::CatalogError;

/// Contributing fields and the distinct failed reads for one variant operand.
#[derive(Clone)]
pub(crate) struct VariantEvidence {
    pub(crate) origin: FieldOrigin,
    pub(crate) failed_source_uses: Vec<SourceUseRef>,
}

impl VariantEvidence {
    pub(crate) fn from_uses(sources: &SourceUses, uses: &[SourceUse], complete: bool) -> Self {
        let mut failed_source_uses = Vec::new();
        if sources.provenance_mode() == ProvenanceMode::Full {
            failed_source_uses.extend(
                uses.iter()
                    .filter(|used| used.role() == SourceUseRole::Attempted)
                    .map(|used| used.reference().clone()),
            );
            failed_source_uses.sort_unstable();
            failed_source_uses.dedup();
        }
        Self {
            origin: sources.origin(uses, complete),
            failed_source_uses,
        }
    }

    pub(crate) const fn from_origin(origin: FieldOrigin) -> Self {
        Self {
            origin,
            failed_source_uses: Vec::new(),
        }
    }

    pub(crate) fn join<'evidence>(
        sources: &SourceUses,
        inputs: impl IntoIterator<Item = &'evidence Self>,
        complete: bool,
    ) -> Result<Self, CatalogError> {
        Self::try_join(sources, inputs.into_iter().map(Ok), complete)
    }

    pub(crate) fn try_join<'evidence>(
        sources: &SourceUses,
        inputs: impl IntoIterator<Item = Result<&'evidence Self, CatalogError>>,
        complete: bool,
    ) -> Result<Self, CatalogError> {
        let mut proofs = Vec::new();
        let mut failed_source_uses = Vec::new();
        for input in inputs {
            let input = input?;
            proofs.push(&input.origin);
            failed_source_uses.extend(input.failed_source_uses.iter().cloned());
        }
        failed_source_uses.sort_unstable();
        failed_source_uses.dedup();
        Ok(Self {
            origin: sources.origin_with_origins(proofs, complete)?,
            failed_source_uses,
        })
    }
}
