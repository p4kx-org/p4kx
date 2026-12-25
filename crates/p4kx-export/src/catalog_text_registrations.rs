// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::btree_map::Entry;
use std::slice;

use p4kx_extraction::{EvidenceMode, ProvenanceMode, SourceUse, SourceUseRole, SourceUses};

use super::{CatalogProjection, CatalogTextRegistry, Pending, PendingLookup, RegistryState};
use crate::{CatalogError, ExportAccountingError};

impl Pending<'_> {
    pub(super) fn register(
        &mut self,
        uses: &SourceUses,
        lookup: PendingLookup,
        payload: SourceUse,
        selector: SourceUse,
    ) {
        if !self.covers_markers(uses, lookup, &payload, &selector) {
            self.payloads.push(payload);
            self.selectors.push(selector);
        }
    }

    #[must_use]
    fn covers_markers(
        &self,
        uses: &SourceUses,
        lookup: PendingLookup,
        payload: &SourceUse,
        selector: &SourceUse,
    ) -> bool {
        // A single representative bounds comparison work even for mixed or incomplete evidence.
        let Some((first_payload, first_selector)) =
            self.payloads.first().zip(self.selectors.first())
        else {
            return false;
        };
        uses.provenance_mode() == ProvenanceMode::MarkersOnly
            && uses.evidence_mode() == EvidenceMode::Checked
            && matches!(lookup, PendingLookup::Checked { .. })
            && self.lookup == lookup
            && same_marker(uses, SourceUseRole::Payload, first_payload, payload)
            && same_marker(uses, SourceUseRole::Selector, first_selector, selector)
    }
}

#[must_use]
fn same_marker(
    uses: &SourceUses,
    role: SourceUseRole,
    first: &SourceUse,
    next: &SourceUse,
) -> bool {
    if first.role() != role
        || next.role() != role
        || first.description().source() != next.description().source()
        || first.description().scope() != next.description().scope()
    {
        return false;
    }
    // Foreign and opaque contributions cannot form a complete marker in this inventory.
    let marker = uses.origin(slice::from_ref(first), true);
    marker.source_set_complete() && marker == uses.origin(slice::from_ref(next), true)
}

impl CatalogTextRegistry<'_> {
    /// Retains no lookup rows when callers consume only canonical text identifiers.
    pub(crate) fn identifiers_only() -> Self {
        Self {
            identifiers_only: true,
            ..Self::default()
        }
    }
}

impl<'source> CatalogProjection<'_, 'source> {
    /// Stages text registrations against the same observed inputs.
    pub(crate) const fn with_text_registry<'staged>(
        &'staged self,
        registry: &'staged CatalogTextRegistry<'source>,
    ) -> CatalogProjection<'staged, 'source> {
        CatalogProjection { registry, ..*self }
    }

    /// Moves staged text registrations into this projection's registry.
    pub(crate) fn commit_text_registrations(
        &self,
        staged: &CatalogProjection<'_, 'source>,
    ) -> Result<(), CatalogError> {
        if std::ptr::eq(self.registry, staged.registry)
            || !std::ptr::eq(self.texts, staged.texts)
            || !self
                .origins()
                .uses
                .is_same_inventory(&staged.origins().uses)
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }

        let incoming = std::mem::take(&mut *crate::export_evidence_lock::lock(
            &staged.registry.state,
        )?);
        crate::export_evidence_lock::lock(&self.registry.state)?
            .merge(incoming, &self.origins().uses);
        Ok(())
    }
}

impl RegistryState<'_> {
    fn merge(&mut self, incoming: Self, uses: &SourceUses) {
        for (key, row) in incoming.pending {
            match self.pending.entry(key) {
                Entry::Vacant(entry) => {
                    entry.insert(row);
                }
                Entry::Occupied(mut entry) => {
                    let current = entry.get_mut();
                    if let ([payload], [selector]) =
                        (row.payloads.as_slice(), row.selectors.as_slice())
                        && current.covers_markers(uses, row.lookup, payload, selector)
                    {
                        continue;
                    }
                    current.payloads.extend(row.payloads);
                    current.selectors.extend(row.selectors);
                }
            }
        }
        self.coverage.merge(incoming.coverage);
    }
}
