// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, FieldOrigin, SourceUses};

use crate::variant_evidence::VariantEvidence;
use crate::{CatalogError, ExportAccountingError};

/// Whether an operand can decide the variant, with its proof only on checked reads.
#[derive(Clone)]
pub(crate) enum Comparison {
    Checked(VariantEvidence),
    Readable,
    Unreadable,
}

impl Comparison {
    pub(crate) const fn from_readable(readable: bool) -> Self {
        if readable {
            Self::Readable
        } else {
            Self::Unreadable
        }
    }

    pub(crate) fn from_field(
        uses: &SourceUses,
        origin: &FieldOrigin,
        readable: bool,
    ) -> Result<Self, CatalogError> {
        let field = uses.origin_with_origins([origin], readable)?;
        Ok(match uses.evidence_mode() {
            EvidenceMode::Checked => Self::Checked(VariantEvidence::from_origin(field)),
            EvidenceMode::ValuesOnly => Self::from_readable(readable),
        })
    }

    pub(crate) fn readable(&self) -> bool {
        match self {
            Self::Checked(evidence) => evidence.origin.source_set_complete(),
            Self::Readable => true,
            Self::Unreadable => false,
        }
    }

    pub(crate) fn checked(&self) -> Result<&VariantEvidence, CatalogError> {
        match self {
            Self::Checked(evidence) => Ok(evidence),
            Self::Readable | Self::Unreadable => {
                Err(ExportAccountingError::MissingFieldInspection.into())
            }
        }
    }

    pub(crate) fn join<'read>(
        uses: &SourceUses,
        inputs: impl IntoIterator<Item = &'read Self>,
    ) -> Result<Self, CatalogError> {
        let inputs = inputs.into_iter();
        match uses.evidence_mode() {
            EvidenceMode::Checked => {
                VariantEvidence::try_join(uses, inputs.map(Self::checked), true).map(Self::Checked)
            }
            EvidenceMode::ValuesOnly => {
                let mut readable = true;
                for input in inputs {
                    match input {
                        Self::Readable => {}
                        Self::Unreadable => readable = false,
                        Self::Checked(_) => {
                            return Err(ExportAccountingError::ConflictingSourceDatum.into());
                        }
                    }
                }
                Ok(Self::from_readable(readable))
            }
        }
    }
}

/// Values-only groups need one readability bit, even for many uncertain peers.
#[derive(Default)]
pub(crate) enum ComparisonInputs {
    #[default]
    Empty,
    Checked(Vec<Comparison>),
    ValuesOnly {
        readable: bool,
    },
}

impl ComparisonInputs {
    pub(crate) fn push(&mut self, input: Comparison) -> Result<(), CatalogError> {
        match (self, input) {
            (slot @ Self::Empty, proof @ Comparison::Checked(_)) => {
                *slot = Self::Checked(vec![proof]);
            }
            (Self::Checked(proofs), proof @ Comparison::Checked(_)) => proofs.push(proof),
            (slot @ Self::Empty, value) => {
                *slot = Self::ValuesOnly {
                    readable: value.readable(),
                };
            }
            (Self::ValuesOnly { readable }, Comparison::Unreadable) => *readable = false,
            (Self::ValuesOnly { .. }, Comparison::Readable) => {}
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
        Ok(())
    }

    pub(crate) const fn operands(&self) -> &[Comparison] {
        static READABLE: [Comparison; 1] = [Comparison::Readable];
        static UNREADABLE: [Comparison; 1] = [Comparison::Unreadable];
        match self {
            Self::Empty => &[],
            Self::Checked(proofs) => proofs.as_slice(),
            Self::ValuesOnly { readable: true } => &READABLE,
            Self::ValuesOnly { readable: false } => &UNREADABLE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CatalogError, Comparison, ComparisonInputs};

    #[test]
    fn values_only_peers_share_one_operand_after_a_failure() -> Result<(), CatalogError> {
        let mut inputs = ComparisonInputs::default();
        for operand in [
            Comparison::Readable,
            Comparison::Unreadable,
            Comparison::Unreadable,
            Comparison::Readable,
        ] {
            inputs.push(operand)?;
        }
        assert!(
            matches!(inputs.operands(), [Comparison::Unreadable]),
            "the last readable peer cannot erase an earlier failure or add another operand"
        );
        Ok(())
    }
}
