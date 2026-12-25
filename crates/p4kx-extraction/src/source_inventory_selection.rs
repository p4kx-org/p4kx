// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::{self, Debug, Formatter};
use std::sync::{Arc, OnceLock};

use serde::{Serialize, Serializer};

use super::{PhysicalSource, PhysicalSourceRef, SourceInventory, use_rows};
use crate::source_evidence_error::SourceEvidenceError;
use crate::source_packed_use::PackedSourceUse;
use crate::source_use::{SourceUseDescription, SourceUseRef};

/// Selected observations and physical ancestry from one frozen source inventory.
#[derive(Debug, Serialize)]
#[must_use]
pub struct SourceInventorySelection<'inventory> {
    sources: Vec<&'inventory PhysicalSource>,
    uses: SelectedUses<'inventory>,
}

#[derive(Default)]
struct SelectedUses<'inventory> {
    live: Vec<&'inventory SourceUseDescription>,
    packed: Vec<(&'inventory Arc<str>, &'inventory PackedSourceUse)>,
    expanded: OnceLock<Vec<SourceUseDescription>>,
}

impl SourceInventorySelection<'_> {
    /// Borrows the selected physical sources in their original identifier order.
    pub fn iter_sources(&self) -> impl ExactSizeIterator<Item = &PhysicalSource> {
        self.sources.iter().copied()
    }

    /// Borrows the selected observations in identifier order, caching selected packed rows.
    pub fn iter_uses(&self) -> impl ExactSizeIterator<Item = &SourceUseDescription> {
        let expanded = self
            .uses
            .expanded
            .get_or_init(|| self.uses.restore().collect());
        use_rows::merge(self.uses.live.iter().copied(), expanded.iter())
    }

    pub(crate) fn use_views(&self) -> impl ExactSizeIterator<Item = Cow<'_, SourceUseDescription>> {
        self.uses.views()
    }
}

impl<'inventory> SelectedUses<'inventory> {
    fn sources(&self) -> impl Iterator<Item = &'inventory PhysicalSourceRef> {
        let live = self.live.iter().map(|&row| row.source());
        let packed = self.packed.iter().map(|&(_, row)| row.source());
        live.chain(packed)
    }

    fn restore(&self) -> impl ExactSizeIterator<Item = SourceUseDescription> {
        self.packed.iter().map(|(id, row)| row.restore(id))
    }

    fn views(&self) -> impl ExactSizeIterator<Item = Cow<'_, SourceUseDescription>> {
        let live = self.live.iter().copied().map(Cow::Borrowed);
        use_rows::merge(live, self.restore().map(Cow::Owned))
    }
}

impl Debug for SelectedUses<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.views()).finish()
    }
}

impl Serialize for SelectedUses<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.views())
    }
}

impl SourceInventory {
    /// Selects registered uses and their physical ancestry in stable identifier order.
    ///
    /// # Errors
    /// Returns an error for a foreign use reference or missing source ancestry.
    pub fn select_uses<'reference>(
        &self,
        references: impl IntoIterator<Item = &'reference SourceUseRef>,
    ) -> Result<SourceInventorySelection<'_>, SourceEvidenceError> {
        let mut uses = SelectedUses::default();
        let mut seen = HashSet::new();
        for reference in references {
            let supplied = reference
                .registered_text()
                .ok_or(SourceEvidenceError::ForeignEvidence)?;
            // Equal text may come from another inventory even after a genuine use.
            let original = if let Some(previous) = seen.replace(supplied) {
                previous
            } else if let Some(row) = self.uses.live(supplied) {
                uses.live.push(row);
                row.id()
                    .registered_text()
                    .ok_or(SourceEvidenceError::ForeignEvidence)?
            } else {
                let (id, row) = self
                    .uses
                    .packed(supplied)
                    .ok_or(SourceEvidenceError::ForeignEvidence)?;
                uses.packed.push((id, row));
                id
            };
            if !Arc::ptr_eq(original, supplied) {
                return Err(SourceEvidenceError::ForeignEvidence);
            }
        }
        drop(seen);
        uses.live.sort_unstable_by_key(|&row| row.id());
        uses.packed.sort_unstable_by_key(|(id, _)| *id);
        let sources = self.selected_sources(uses.sources())?;
        Ok(SourceInventorySelection { sources, uses })
    }

    fn selected_sources<'inventory>(
        &'inventory self,
        references: impl IntoIterator<Item = &'inventory PhysicalSourceRef>,
    ) -> Result<Vec<&'inventory PhysicalSource>, SourceEvidenceError> {
        let mut pending: BTreeSet<_> = references.into_iter().collect();
        let mut selected = BTreeMap::new();
        while let Some(reference) = pending.pop_first() {
            if let Entry::Vacant(entry) = selected.entry(reference) {
                let source = self
                    .sources
                    .find(|source| source.id().cmp(entry.key()))
                    .ok_or(SourceEvidenceError::ForeignEvidence)?;
                pending.extend(source.ancestors());
                entry.insert(source);
            }
        }
        Ok(selected.into_values().collect())
    }
}
