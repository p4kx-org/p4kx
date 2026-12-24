// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, SourceUses, SourcedValue};

use crate::CatalogError;
use crate::playability_rules::PurchaseRank;
use crate::variant_evidence::VariantEvidence;
pub(crate) use crate::variants::comparison::Comparison;

impl Comparison {
    pub(crate) fn with_rank(
        &self,
        uses: &SourceUses,
        rank: &SourcedValue<PurchaseRank>,
    ) -> Result<Self, CatalogError> {
        let ranked = rank.value().is_some();
        if uses.evidence_mode() == EvidenceMode::ValuesOnly {
            uses.origin_with_origins([rank.origin()], false)?;
            return Self::join(uses, [self, &Self::from_readable(ranked)]);
        }
        let evidence = VariantEvidence::from_origin(rank.origin().clone());
        VariantEvidence::join(uses, [self.checked()?, &evidence], ranked).map(Self::Checked)
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::{EvidenceMode, SourceEvidenceError, SourceUses, SourceValue};

    use super::{CatalogError, Comparison, PurchaseRank};

    #[test]
    fn unassessed_rank_cannot_cross_inventories() {
        let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
        let foreign = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
        let rank = foreign.value(SourceValue::Present(PurchaseRank::Player), &[], false);
        assert!(
            matches!(
                Comparison::Readable.with_rank(&uses, &rank),
                Err(CatalogError::SourceEvidence(
                    SourceEvidenceError::ForeignEvidence
                ))
            ),
            "an unassessed purchase rank still belongs to one source inventory"
        );
    }
}
