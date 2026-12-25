// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::{self, Debug, Formatter};
use std::sync::Arc;

use serde::{Serialize, Serializer};

use super::use_rows::{self, ROWS_PER_PAGE, UsePages};
use super::{PhysicalSource, PhysicalSourceRef, SourceInventory};
use crate::FieldOrigin;
use crate::source_evidence_error::SourceEvidenceError;
use crate::source_packed_use::PackedSourceUse;
use crate::source_use::storage::LocationStorage;
use crate::source_use::{SourceUseDescription, SourceUseRef};

/// Selected observations and physical ancestry from one frozen source inventory.
#[derive(Debug, Serialize)]
#[must_use]
pub struct SourceInventorySelection<'inventory> {
    sources: Vec<&'inventory PhysicalSource>,
    uses: SelectedUses<'inventory>,
}

struct SelectedPackedRow<'inventory> {
    id: SourceUseRef,
    row: &'inventory PackedSourceUse,
}

impl SelectedPackedRow<'_> {
    #[must_use]
    fn restore(&self, storage: LocationStorage) -> SourceUseDescription {
        self.row.restore_with_id(self.id.clone(), storage)
    }
}

#[derive(Default)]
struct SelectedUses<'inventory> {
    live: Vec<&'inventory SourceUseDescription>,
    packed: Vec<SelectedPackedRow<'inventory>>,
    pages: UsePages,
}

impl SourceInventorySelection<'_> {
    /// Borrows the selected physical sources in their original identifier order.
    pub fn iter_sources(&self) -> impl ExactSizeIterator<Item = &PhysicalSource> {
        self.sources.iter().copied()
    }

    /// Borrows selected observations in identifier order, restoring packed rows a page at a time.
    /// Each page retains its owned coordinates. Use [`Self::visit_uses`] for transient borrows.
    pub fn iter_uses(&self) -> impl ExactSizeIterator<Item = &SourceUseDescription> {
        SelectedUseIter {
            uses: &self.uses,
            live: &self.uses.live,
            packed: &self.uses.packed,
            current: &[],
        }
    }

    /// Visits selected observations in identifier order without caching restored packed rows.
    ///
    /// # Errors
    ///
    /// Stops at the first error from the visitor and returns it unchanged.
    pub fn visit_uses<E>(
        &self,
        visit: impl FnMut(&SourceUseDescription) -> Result<(), E>,
    ) -> Result<(), E> {
        use_rows::visit(self.uses.views(), visit)
    }

    /// Counts distinct selected observations without restoring packed rows.
    #[must_use]
    pub fn use_count(&self) -> usize {
        self.uses.views().len()
    }
}

impl<'inventory> SelectedUses<'inventory> {
    fn sources(&self) -> impl Iterator<Item = &'inventory PhysicalSourceRef> {
        let live = self.live.iter().map(|&row| row.source());
        let packed = self.packed.iter().map(|packed| packed.row.source());
        live.chain(packed)
    }

    fn restored_page_from(&self, offset: usize) -> Option<&[SourceUseDescription]> {
        let index = offset / ROWS_PER_PAGE;
        let page = use_rows::page(&self.pages, self.packed.len(), offset)?;
        let chunk = self.packed.chunks(ROWS_PER_PAGE).nth(index)?;
        page.get_or_init(|| {
            chunk
                .iter()
                .map(|packed| packed.restore(LocationStorage::Inline))
                .collect()
        })
        .get(offset % ROWS_PER_PAGE..)
    }

    fn views(&self) -> impl ExactSizeIterator<Item = Cow<'_, SourceUseDescription>> {
        let live = self.live.iter().copied().map(Cow::Borrowed);
        let packed = self
            .packed
            .iter()
            .map(|packed| Cow::Owned(packed.restore(LocationStorage::Deferred)));
        use_rows::merge(live, packed)
    }
}

struct SelectedUseIter<'selection> {
    uses: &'selection SelectedUses<'selection>,
    live: &'selection [&'selection SourceUseDescription],
    packed: &'selection [SelectedPackedRow<'selection>],
    current: &'selection [SourceUseDescription],
}

impl<'selection> Iterator for SelectedUseIter<'selection> {
    type Item = &'selection SourceUseDescription;

    fn next(&mut self) -> Option<Self::Item> {
        let Some((packed, rest)) = self.packed.split_first() else {
            return self.live.split_off_first().copied();
        };
        if self.live.first().is_some_and(|row| row.id() <= &packed.id) {
            return self.live.split_off_first().copied();
        }
        if self.current.is_empty() {
            let offset = self.uses.packed.len() - self.packed.len();
            self.current = self.uses.restored_page_from(offset)?;
        }
        self.packed = rest;
        self.current.split_off_first()
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        let skipped = n.min(self.len());
        let mut min_live = skipped.saturating_sub(self.packed.len());
        let mut max_live = skipped.min(self.live.len());
        while min_live < max_live {
            let candidate = min_live.midpoint(max_live);
            let live = self.live.get(candidate)?;
            // A live row belongs to the skipped prefix if it precedes the packed row it displaces.
            let packed = self.packed.get(skipped - candidate - 1)?;
            if live.id() <= &packed.id {
                min_live = candidate + 1;
            } else {
                max_live = candidate;
            }
        }
        let packed = skipped - min_live;
        self.live.split_off(..min_live)?;
        self.packed.split_off(..packed)?;
        self.current = self.current.get(packed..).unwrap_or_default();
        self.next()
    }

    fn last(mut self) -> Option<Self::Item> {
        self.nth(self.len().checked_sub(1)?)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let length = self.len();
        (length, Some(length))
    }

    fn count(self) -> usize {
        self.len()
    }
}

impl ExactSizeIterator for SelectedUseIter<'_> {
    fn len(&self) -> usize {
        self.live.len() + self.packed.len()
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
    /// Selects field contributors, additional references and their ancestry in identifier order.
    /// This checks membership. Callers verify any required roles for additional references.
    ///
    /// # Errors
    /// Returns an error for a foreign use reference or missing source ancestry.
    pub fn select_field_uses<'evidence>(
        &self,
        origins: impl IntoIterator<Item = &'evidence FieldOrigin>,
        additional: impl IntoIterator<Item = &'evidence SourceUseRef>,
    ) -> Result<SourceInventorySelection<'_>, SourceEvidenceError> {
        self.select_uses(FieldOrigin::selection_refs(origins).chain(additional))
    }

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
            // The inventory keeps every verified allocation alive, even across distinct handles.
            if !seen.insert(Arc::as_ptr(supplied).addr()) {
                continue;
            }
            if let Some(row) = self.uses.live(supplied) {
                let id = row
                    .id()
                    .registered_text()
                    .ok_or(SourceEvidenceError::ForeignEvidence)?;
                verify_identity(id, supplied)?;
                uses.live.push(row);
            } else {
                let (id, row) = self
                    .uses
                    .packed(supplied)
                    .ok_or(SourceEvidenceError::ForeignEvidence)?;
                verify_identity(id, supplied)?;
                uses.packed.push(SelectedPackedRow {
                    id: reference.clone(),
                    row,
                });
            }
        }
        drop(seen);
        uses.live.shrink_to_fit();
        uses.packed.shrink_to_fit();
        uses.live.sort_unstable_by_key(|&row| row.id());
        uses.packed
            .sort_unstable_by(|left, right| left.id.cmp(&right.id));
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

fn verify_identity(original: &Arc<str>, supplied: &Arc<str>) -> Result<(), SourceEvidenceError> {
    if Arc::ptr_eq(original, supplied) {
        Ok(())
    } else {
        Err(SourceEvidenceError::ForeignEvidence)
    }
}

#[cfg(test)]
#[path = "source_inventory_selection_tests.rs"]
mod tests;
