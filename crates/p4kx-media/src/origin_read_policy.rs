// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, OriginReaderLimits};

use crate::MediaError;
use crate::origin_contract::OriginReceipts;

// Logical storage charges each decoded reference as an owned string plus its UTF-8 bytes.
pub(crate) const REFERENCE_OVERHEAD: usize = size_of::<String>();

/// Finite consumer storage policy independent of producer admission.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OriginReadPolicy {
    pub(crate) line_bytes: u64,
    pub(crate) inventory_bytes: u64,
    pub(crate) fields: OriginReaderLimits,
}

impl OriginReadPolicy {
    pub(crate) fn from_receipts(receipts: &OriginReceipts) -> Self {
        let line_bytes = receipts
            .sources
            .size
            .max(receipts.uses.size)
            .max(receipts.sets.size)
            .max(receipts.fields.size);
        let inventory_bytes = receipts
            .sources
            .size
            .saturating_add(receipts.uses.size)
            .saturating_add(receipts.sets.size)
            .saturating_mul((1 + size_of::<FieldOrigin>() + REFERENCE_OVERHEAD) as u64);
        let field_bytes = usize::try_from(line_bytes).unwrap_or(usize::MAX);
        Self {
            line_bytes,
            inventory_bytes,
            fields: field_limits(field_bytes),
        }
    }
}

#[must_use]
pub(crate) const fn field_limits(bytes: usize) -> OriginReaderLimits {
    OriginReaderLimits {
        fields: bytes,
        metadata_bytes: bytes
            .saturating_mul(1 + REFERENCE_OVERHEAD)
            .saturating_add(size_of::<FieldOrigin>()),
        path_bytes: bytes,
        field_uses: bytes,
        reference_bytes: bytes,
    }
}

/// Tracks only retained descriptive inventory storage.
pub(crate) struct InventoryBudget {
    remaining: u64,
}

impl InventoryBudget {
    pub(crate) const fn new(policy: OriginReadPolicy) -> Self {
        Self {
            remaining: policy.inventory_bytes,
        }
    }

    pub(crate) fn charge(&mut self, bytes: usize) -> Result<(), MediaError> {
        let bytes = u64::try_from(bytes).map_err(|_| {
            MediaError::Destination("inventory storage is not representable".into())
        })?;
        self.remaining = self.remaining.checked_sub(bytes).ok_or_else(|| {
            MediaError::Destination("origin inventory exceeds the reader storage policy".into())
        })?;
        Ok(())
    }
}
