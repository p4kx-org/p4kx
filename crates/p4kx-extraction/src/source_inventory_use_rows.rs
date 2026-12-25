// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::{Borrow, Cow};
use std::collections::btree_map;
use std::fmt::{self, Debug, Formatter};
use std::iter::{self, Peekable};
use std::slice;
use std::sync::{Arc, OnceLock};

use serde::{Serialize, Serializer};

use crate::source_packed_use::{PackedSourceUse, PackedUseTree};
use crate::source_use::storage::LocationStorage;
use crate::source_use::{SourceUseDescription, SourceUseRef};

pub(super) const ROWS_PER_PAGE: usize = 64;

type PackedRow<'inventory> = (&'inventory Arc<str>, &'inventory PackedSourceUse);
type UsePage = OnceLock<Box<[SourceUseDescription]>>;
pub(super) type UsePages = OnceLock<Box<[UsePage]>>;

pub(super) fn page(pages: &UsePages, total: usize, offset: usize) -> Option<&UsePage> {
    if offset >= total {
        return None;
    }
    let pages = pages.get_or_init(|| {
        iter::repeat_with(UsePage::new)
            .take(total.div_ceil(ROWS_PER_PAGE))
            .collect()
    });
    pages.get(offset / ROWS_PER_PAGE)
}

#[must_use]
fn restore((id, row): PackedRow<'_>) -> SourceUseDescription {
    row.restore(id)
}

/// Sorted use rows with lazily expanded borrowed views.
#[derive(Clone)]
pub(super) struct FrozenUseRows(Arc<UseRows>);

struct UseRows {
    live: Vec<Arc<SourceUseDescription>>,
    packed: PackedUseRows,
    expanded: UsePages,
    contiguous: OnceLock<Vec<SourceUseDescription>>,
}

pub(crate) enum PackedUseRows {
    Snapshot(Vec<(Arc<str>, PackedSourceUse)>),
    Sealed(PackedUseTree),
}

impl PackedUseRows {
    fn iter(&self) -> PackedUseIter<'_> {
        match self {
            Self::Snapshot(rows) => PackedUseIter::Snapshot(rows.iter()),
            Self::Sealed(tree) => PackedUseIter::Sealed(tree.iter()),
        }
    }

    fn get(&self, id: &str) -> Option<(&Arc<str>, &PackedSourceUse)> {
        match self {
            Self::Snapshot(rows) => {
                let position = rows
                    .binary_search_by(|(key, _)| key.as_ref().cmp(id))
                    .ok()?;
                rows.get(position).map(|(key, row)| (key, row))
            }
            Self::Sealed(tree) => tree.get_key_value(id),
        }
    }

    const fn len(&self) -> usize {
        match self {
            Self::Snapshot(rows) => rows.len(),
            Self::Sealed(tree) => tree.len(),
        }
    }
}

#[derive(Clone)]
enum PackedUseIter<'a> {
    Snapshot(slice::Iter<'a, (Arc<str>, PackedSourceUse)>),
    Sealed(btree_map::Iter<'a, Arc<str>, PackedSourceUse>),
}

impl<'a> Iterator for PackedUseIter<'a> {
    type Item = PackedRow<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Snapshot(rows) => rows.next().map(|(id, row)| (id, row)),
            Self::Sealed(tree) => tree.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let length = self.len();
        (length, Some(length))
    }
}

impl ExactSizeIterator for PackedUseIter<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Snapshot(rows) => rows.len(),
            Self::Sealed(tree) => tree.len(),
        }
    }
}

impl FrozenUseRows {
    pub(super) fn new(live: Vec<Arc<SourceUseDescription>>, packed: PackedUseRows) -> Self {
        Self(Arc::new(UseRows {
            live,
            packed,
            expanded: OnceLock::new(),
            contiguous: OnceLock::new(),
        }))
    }

    #[cfg(test)]
    #[must_use]
    pub(super) fn cached_pages(&self) -> &UsePages {
        &self.0.expanded
    }

    pub(super) fn iter(&self) -> impl ExactSizeIterator<Item = &SourceUseDescription> {
        InventoryUseIter {
            rows: &self.0,
            live: &self.0.live,
            packed: self.0.packed.iter().peekable(),
            current: &[],
        }
    }

    #[must_use]
    pub(super) fn live(&self, id: &str) -> Option<&SourceUseDescription> {
        let position = self
            .0
            .live
            .binary_search_by(|row| row.id().as_str().cmp(id))
            .ok()?;
        self.0.live.get(position).map(Arc::as_ref)
    }

    #[must_use]
    pub(super) fn packed(&self, id: &str) -> Option<(&Arc<str>, &PackedSourceUse)> {
        self.0.packed.get(id)
    }

    pub(super) fn len(&self) -> usize {
        self.0.live.len() + self.0.packed.len()
    }

    pub(super) fn as_slice(&self) -> &[SourceUseDescription] {
        self.0
            .contiguous
            .get_or_init(|| self.views().map(Cow::into_owned).collect())
    }

    pub(super) fn views(&self) -> impl ExactSizeIterator<Item = Cow<'_, SourceUseDescription>> {
        let live = self.0.live.iter().map(|row| Cow::Borrowed(row.as_ref()));
        let mut scratch = None;
        let packed = self.0.packed.iter().map(move |(text, row)| {
            let id = SourceUseRef::reuse_registered(&mut scratch, Arc::clone(text));
            Cow::Owned(row.restore_with_id(id, LocationStorage::Deferred))
        });
        merge(live, packed)
    }
}

struct InventoryUseIter<'inventory> {
    rows: &'inventory UseRows,
    live: &'inventory [Arc<SourceUseDescription>],
    packed: Peekable<PackedUseIter<'inventory>>,
    current: &'inventory [SourceUseDescription],
}

impl<'inventory> InventoryUseIter<'inventory> {
    fn next_page(&mut self) -> Option<&'inventory [SourceUseDescription]> {
        let total = self.rows.packed.len();
        let slot = page(&self.rows.expanded, total, total - self.packed.len())?;
        let mut chunk = self.packed.by_ref().take(ROWS_PER_PAGE);
        let rows = slot.get_or_init(|| chunk.by_ref().map(restore).collect());
        // A cache hit leaves the raw cursor at the start of this page.
        if let Some(last) = chunk.len().checked_sub(1) {
            chunk.nth(last)?;
        }
        Some(rows)
    }
}

impl<'inventory> Iterator for InventoryUseIter<'inventory> {
    type Item = &'inventory SourceUseDescription;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(live) = self.live.first() {
            let packed_id = match self.current.first() {
                Some(row) => Some(row.id().as_str()),
                None => self.packed.peek().map(|(id, _)| id.as_ref()),
            };
            if packed_id.is_none_or(|id| live.id().as_str() <= id) {
                return self.live.split_off_first().map(Arc::as_ref);
            }
        }
        if self.current.is_empty() {
            self.current = self.next_page()?;
        }
        self.current.split_off_first()
    }

    fn nth(&mut self, mut n: usize) -> Option<Self::Item> {
        while n > 0 && !self.current.is_empty() {
            self.next()?;
            n -= 1;
        }
        loop {
            let count = self.packed.len().min(ROWS_PER_PAGE);
            if count == 0 || count > n {
                break;
            }
            // The final packed identifier bounds the live rows interleaved with this page.
            let mut after = self.packed.clone();
            let (last, _) = after.nth(count - 1)?;
            let live = self
                .live
                .partition_point(|row| row.id().as_str() <= last.as_ref());
            if count + live > n {
                break;
            }
            self.live.split_off(..live)?;
            self.packed = after;
            n -= count + live;
        }
        for _ in 0..n {
            self.next()?;
        }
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

impl ExactSizeIterator for InventoryUseIter<'_> {
    fn len(&self) -> usize {
        self.live.len() + self.current.len() + self.packed.len()
    }
}

impl Debug for FrozenUseRows {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.views()).finish()
    }
}

impl PartialEq for FrozenUseRows {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.views().eq(other.views())
    }
}

impl Eq for FrozenUseRows {}

impl Serialize for FrozenUseRows {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.views())
    }
}

pub(super) fn visit<'rows, E>(
    rows: impl IntoIterator<Item = Cow<'rows, SourceUseDescription>>,
    mut visitor: impl FnMut(&SourceUseDescription) -> Result<(), E>,
) -> Result<(), E> {
    for row in rows {
        visitor(row.as_ref())?;
    }
    Ok(())
}

pub(super) fn merge<Row, Left, Right>(
    left: Left,
    right: Right,
) -> impl ExactSizeIterator<Item = Row>
where
    Row: Borrow<SourceUseDescription>,
    Left: ExactSizeIterator<Item = Row>,
    Right: ExactSizeIterator<Item = Row>,
{
    OrderedUseRows {
        left: left.peekable(),
        right: right.peekable(),
    }
}

struct OrderedUseRows<Left: Iterator, Right: Iterator> {
    left: Peekable<Left>,
    right: Peekable<Right>,
}

impl<Row, Left, Right> Iterator for OrderedUseRows<Left, Right>
where
    Row: Borrow<SourceUseDescription>,
    Left: ExactSizeIterator<Item = Row>,
    Right: ExactSizeIterator<Item = Row>,
{
    type Item = Row;

    fn next(&mut self) -> Option<Self::Item> {
        match (self.left.peek(), self.right.peek()) {
            (Some(left), Some(right)) if left.borrow().id() <= right.borrow().id() => {
                self.left.next()
            }
            (_, Some(_)) => self.right.next(),
            (_, None) => self.left.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let length = self.len();
        (length, Some(length))
    }
}

impl<Row, Left, Right> ExactSizeIterator for OrderedUseRows<Left, Right>
where
    Row: Borrow<SourceUseDescription>,
    Left: ExactSizeIterator<Item = Row>,
    Right: ExactSizeIterator<Item = Row>,
{
    fn len(&self) -> usize {
        self.left.len() + self.right.len()
    }
}

#[cfg(test)]
#[path = "source_inventory_use_lookup_tests.rs"]
mod lookup_tests;
