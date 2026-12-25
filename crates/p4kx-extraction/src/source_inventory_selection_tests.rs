// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert::Infallible;
use std::error::Error;
use std::sync::{Arc, OnceLock};
use std::{io, ptr, thread};

use super::{ROWS_PER_PAGE, SourceInventorySelection, UsePages};
use crate::source_use::storage::RetainedLocation;
use crate::{
    InputScope, SourceEvidenceError, SourceInput, SourceInventory, SourceLocation, SourceUse,
    SourceUseDescription, SourceUseRef, SourceUseRole, SourceUses,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const PACKED_ROWS: usize = 2 * ROWS_PER_PAGE + 1;
const TOTAL_ROWS: usize = PACKED_ROWS + 3;

struct MixedSources {
    uses: SourceUses,
    live: Vec<SourceUse>,
    ids: Vec<SourceUseRef>,
}

fn mixed_sources() -> TestResult<MixedSources> {
    let uses = SourceUses::with_compact_coordinates();
    let scope = uses.observe(SourceInput::Unknown, InputScope::Payload)?;
    let mut observations = Vec::new();
    for record_index in 0..u32::try_from(TOTAL_ROWS)? {
        observations.push(scope.at(
            SourceLocation::DataForge {
                record_index,
                field: "field".into(),
            },
            SourceUseRole::Payload,
        )?);
    }
    observations.sort_unstable_by(|left, right| left.reference().cmp(right.reference()));
    let mut ids = Vec::new();
    let mut live = Vec::new();
    let indexed = observations.into_iter().enumerate();
    for (index, row) in indexed {
        ids.push(row.reference().clone());
        if [0, ROWS_PER_PAGE + 1, TOTAL_ROWS - 1].contains(&index) {
            live.push(row);
        }
    }
    Ok(MixedSources { uses, live, ids })
}

fn mixed_inventory() -> TestResult<(SourceInventory, Vec<SourceUseRef>)> {
    let MixedSources { uses, live, ids } = mixed_sources()?;
    let inventory = uses.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    drop(live);
    Ok((inventory, ids))
}

fn mixed_inventories() -> TestResult<([SourceInventory; 2], Vec<SourceUseRef>)> {
    let MixedSources { uses, live, ids } = mixed_sources()?;
    uses.compact_record_uses(|| Ok::<(), SourceEvidenceError>(()))?;
    let snapshot = uses.freeze()?;
    let sealed = uses.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    drop(live);
    Ok(([snapshot, sealed], ids))
}

#[must_use]
fn cached_rows(selected: &SourceInventorySelection<'_>) -> usize {
    cached_row_count(&selected.uses.pages)
}

#[must_use]
fn cached_row_count(pages: &UsePages) -> usize {
    let Some(pages) = pages.get() else {
        return 0;
    };
    pages
        .iter()
        .filter_map(OnceLock::get)
        .map(|page| page.len())
        .sum()
}

fn assert_concurrent_rows<'rows, Rows>(
    iter: impl Fn() -> Rows,
    ids: &[SourceUseRef],
    pages: &UsePages,
) -> TestResult
where
    Rows: ExactSizeIterator<Item = &'rows SourceUseDescription> + Send,
{
    let parallel = iter();
    let (first, second) = thread::scope(|threads| {
        let worker = threads.spawn(move || parallel.collect::<Vec<_>>());
        let mut rows = iter();
        let first: Vec<_> = rows.by_ref().collect();
        assert_eq!(rows.size_hint(), (0, Some(0)), "exactly exhausted");
        (first, worker.join())
    });
    let second = second.map_err(|_| "concurrent traversal failed")?;
    assert_eq!(
        cached_row_count(pages),
        PACKED_ROWS,
        "full traversal includes the short tail"
    );
    assert!(
        first.iter().map(|row| row.id()).eq(ids),
        "mixed identifier order"
    );
    assert_eq!(second.len(), ids.len(), "complete concurrent pass");
    assert!(
        first
            .into_iter()
            .zip(second)
            .all(|(left, right)| ptr::eq(left, right)),
        "both iterators borrow the same descriptions"
    );
    Ok(())
}

#[test]
fn inventory_prefix_and_repeat_reads_cache_only_the_pages_reached() -> TestResult {
    let (inventories, ids) = mixed_inventories()?;
    for inventory in inventories {
        let pages = inventory.uses.cached_pages();
        assert_eq!(inventory.iter_uses().len(), ids.len(), "untouched length");
        assert_eq!(inventory.iter_uses().count(), ids.len(), "direct count");
        let mut rows = inventory.iter_uses();
        assert_eq!(
            rows.next().map(SourceUseDescription::id),
            ids.first(),
            "leading live row"
        );
        assert!(
            pages.get().is_none(),
            "no packed lookahead for length or live reads"
        );
        let head = rows.next().ok_or("missing first packed row")?;
        assert_eq!(
            cached_row_count(pages),
            ROWS_PER_PAGE,
            "only the first page"
        );
        let repeated = inventory
            .iter_uses()
            .nth(1)
            .ok_or("missing repeated packed row")?;
        assert!(ptr::eq(head, repeated), "repeat reads reuse the first page");
        let middle = ROWS_PER_PAGE + 1;
        assert_eq!(
            rows.nth(ROWS_PER_PAGE - 1).map(SourceUseDescription::id),
            ids.get(middle),
            "interleaved live row"
        );
        assert_eq!(cached_row_count(pages), ROWS_PER_PAGE, "no next page yet");
        assert_eq!(rows.count(), ids.len() - middle - 1, "remaining count");
        assert_eq!(
            cached_row_count(pages),
            ROWS_PER_PAGE,
            "count leaves the tail packed"
        );
    }
    Ok(())
}

#[test]
fn sparse_inventory_reads_skip_whole_pages_and_preserve_concurrent_borrows() -> TestResult {
    let (inventories, ids) = mixed_inventories()?;
    for inventory in inventories {
        let pages = inventory.uses.cached_pages();
        let mut exhausted = inventory.iter_uses();
        assert!(exhausted.nth(usize::MAX).is_none(), "past end");
        assert_eq!(exhausted.len(), 0, "exhausted length");
        assert_eq!(
            inventory.iter_uses().last().map(SourceUseDescription::id),
            ids.last(),
            "live tail"
        );
        assert!(pages.get().is_none(), "whole skipped pages stay packed");
        let mut sparse = inventory.iter_uses();
        let offset = ROWS_PER_PAGE + ROWS_PER_PAGE / 2;
        let target = sparse.nth(offset).ok_or("missing sparse row")?;
        assert_eq!(Some(target.id()), ids.get(offset), "second page");
        assert_eq!(cached_row_count(pages), ROWS_PER_PAGE, "first page skipped");
        assert_eq!(sparse.len(), ids.len() - offset - 1, "partial page remains");
        assert_concurrent_rows(|| inventory.iter_uses(), &ids, pages)?;
        let repeated = inventory.iter_uses().find(|row| row.id() == target.id());
        assert!(
            repeated.is_some_and(|row| ptr::eq(row, target)),
            "sparse row reused"
        );
        assert!(
            inventory.iter_uses().eq(inventory.uses()),
            "all warm pages match the wire order"
        );
    }
    Ok(())
}

#[test]
fn selected_pages_share_verified_handles_and_own_their_locations_inline() -> TestResult {
    let (inventory, ids) = mixed_inventory()?;
    let id = ids.get(1).ok_or("missing first packed ID")?;
    let text = id.registered_text().ok_or("registered packed ID")?;
    let before = Arc::strong_count(text);
    let selected = inventory.select_uses([id, id])?;
    let row = selected.iter_uses().next().ok_or("selected row")?;
    assert_eq!(
        Arc::strong_count(text),
        before,
        "restoring a page shares the verified handle without wrapping its text again"
    );
    let RetainedLocation::Original(inline) = &row.location else {
        return Err("expected an inline page coordinate".into());
    };
    assert!(ptr::eq(row.location(), inline), "no boxed location cache");
    drop(ids);
    selected.visit_uses(|transient| -> TestResult {
        assert_eq!(row, transient, "stable and transient descriptions agree");
        assert_eq!(
            transient.location.compact_is_materialized(),
            Some(false),
            "comparing a transient view does not expand its coordinate"
        );
        assert_eq!(
            transient.location(),
            inline,
            "stable location after dropping IDs"
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn selected_prefix_restores_only_the_packed_pages_reached() -> TestResult {
    let (inventory, ids) = mixed_inventory()?;
    let selected = inventory.select_uses(ids.iter().rev())?;
    assert_eq!(
        selected.uses.packed.len(),
        PACKED_ROWS,
        "two pages and a tail"
    );
    assert_eq!(selected.iter_uses().len(), TOTAL_ROWS, "untouched length");
    assert_eq!(selected.iter_uses().count(), TOTAL_ROWS, "direct count");
    selected.visit_uses(|_| Ok::<(), Infallible>(()))?;
    serde_json::to_writer(io::sink(), &selected)?;
    assert!(
        selected.uses.pages.get().is_none(),
        "length queries and streaming leave the page directory unallocated"
    );

    let mut rows = selected.iter_uses();
    let first = rows.next().ok_or("missing first live row")?;
    assert_eq!(Some(first.id()), ids.first(), "leading live row");
    assert!(selected.uses.pages.get().is_none(), "no packed lookahead");
    let head = rows.next().ok_or("missing packed row")?;
    assert_eq!(cached_rows(&selected), ROWS_PER_PAGE, "first packed page");
    rows.nth(ROWS_PER_PAGE - 1)
        .ok_or("missing middle live row")?;
    assert_eq!(cached_rows(&selected), ROWS_PER_PAGE, "live page boundary");
    assert_eq!(rows.len(), TOTAL_ROWS - ROWS_PER_PAGE - 2, "remaining rows");
    rows.next().ok_or("missing second page")?;
    assert_eq!(
        cached_rows(&selected),
        2 * ROWS_PER_PAGE,
        "tail stays packed"
    );
    let repeated = selected.iter_uses().nth(1).ok_or("missing repeated row")?;
    assert!(
        ptr::eq(head, repeated),
        "extending the cache keeps prior borrows stable"
    );
    Ok(())
}

#[test]
fn sparse_selected_reads_fill_the_target_page_from_its_start() -> TestResult {
    let (inventory, ids) = mixed_inventory()?;
    let selected = inventory.select_uses(ids.iter().rev())?;
    let mut rows = selected.iter_uses();
    let mut expected = ids.iter();
    let offset = ROWS_PER_PAGE + ROWS_PER_PAGE / 2;
    let target = rows.nth(offset).ok_or("missing second-page row")?;
    assert_eq!(
        Some(target.id()),
        expected.nth(offset),
        "seek across live rows"
    );
    assert_eq!(
        cached_rows(&selected),
        ROWS_PER_PAGE,
        "only the target page"
    );
    assert_eq!(
        rows.nth(1).map(SourceUseDescription::id),
        expected.nth(1),
        "seek within a partially consumed page"
    );
    assert_eq!(rows.len(), expected.len(), "exact remaining length");
    assert!(
        rows.map(SourceUseDescription::id).eq(expected),
        "continue through the tail"
    );
    assert_eq!(
        cached_rows(&selected),
        ROWS_PER_PAGE + 1,
        "first page stays packed"
    );

    let repeated = selected.iter_uses().find(|row| row.id() == target.id());
    assert!(
        repeated.is_some_and(|row| ptr::eq(row, target)),
        "sequential iteration reuses the same page after a sparse read"
    );
    Ok(())
}

#[test]
fn selected_seeks_to_live_rows_and_the_last_page_skip_earlier_pages() -> TestResult {
    let (inventory, ids) = mixed_inventory()?;
    let (last_live, before_last) = ids.split_last().ok_or("missing final live row")?;
    let selected = inventory.select_uses(&ids)?;
    let mut rows = selected.iter_uses();
    let middle = ROWS_PER_PAGE + 1;
    assert_eq!(
        rows.nth(middle).map(SourceUseDescription::id),
        ids.get(middle),
        "live row between two packed pages"
    );
    assert_eq!(
        rows.last().map(SourceUseDescription::id),
        Some(last_live),
        "live tail"
    );
    assert!(
        selected.uses.pages.get().is_none(),
        "live seeks need no page directory"
    );

    let truncated = inventory.select_uses(before_last)?;
    assert_eq!(
        truncated.iter_uses().last().map(SourceUseDescription::id),
        before_last.last(),
        "packed tail"
    );
    assert_eq!(cached_rows(&truncated), 1, "only the short last page");
    Ok(())
}

#[test]
fn out_of_range_selected_seeks_exhaust_without_restoring_rows() -> TestResult {
    let (inventory, ids) = mixed_inventory()?;
    let selected = inventory.select_uses(&ids)?;
    for offset in [TOTAL_ROWS, usize::MAX] {
        let mut rows = selected.iter_uses();
        assert!(rows.nth(offset).is_none(), "out of range at {offset}");
        assert_eq!(rows.len(), 0, "empty after seeking to {offset}");
        assert!(rows.next().is_none(), "no further rows after {offset}");
    }
    assert!(
        selected.uses.pages.get().is_none(),
        "skipped all packed rows"
    );
    Ok(())
}

#[test]
fn concurrent_selected_traversals_share_every_row_in_identifier_order() -> TestResult {
    let (inventory, ids) = mixed_inventory()?;
    let selected = inventory.select_uses(ids.iter().rev())?;
    assert_concurrent_rows(|| selected.iter_uses(), &ids, &selected.uses.pages)
}
