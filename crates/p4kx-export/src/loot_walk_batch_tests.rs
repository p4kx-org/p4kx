// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use super::{below, paths, placement_batches, summary};

#[test]
fn placement_batches_borrow_each_original_slice_including_empty_steps() {
    let summaries = HashMap::from([
        (0, summary(&[1, 2], &["root"])),
        (1, summary(&[0], &["one", "two"])),
        (2, summary(&[3], &[])),
    ]);
    let mut batches = placement_batches(0, &summaries);
    assert!(
        batches
            .next()
            .zip(summaries.get(&0))
            .is_some_and(|(batch, original)| std::ptr::eq(batch, original.placed.as_slice())),
        "the root batch borrows its original storage"
    );
    assert_eq!(
        batches.next(),
        Some([].as_slice()),
        "empty intermediates remain observable"
    );
    assert_eq!(
        batches.next(),
        Some([].as_slice()),
        "a missing child also yields an empty step"
    );
    assert!(
        batches
            .next()
            .zip(summaries.get(&1))
            .is_some_and(|(batch, original)| std::ptr::eq(batch, original.placed.as_slice())),
        "the remaining sibling is borrowed in traversal order"
    );
    assert!(
        batches.next().is_none(),
        "the cycle terminates at the visited root"
    );
}

#[test]
fn below_collects_the_root_and_everything_it_places() {
    let summaries = HashMap::from([
        (0, summary(&[1, 2], &["root"])),
        (1, summary(&[3], &["one"])),
        (2, summary(&[3], &["two"])),
        (3, summary(&[], &["three"])),
        (9, summary(&[], &["elsewhere"])),
    ]);
    assert_eq!(
        paths(&below(0, &summaries)),
        ["one", "root", "three", "two"],
        "a container reached twice counts once"
    );
}

#[test]
fn below_ends_a_cycle_where_it_returns() {
    let summaries = HashMap::from([(0, summary(&[1], &["a"])), (1, summary(&[0], &["b"]))]);
    assert_eq!(paths(&below(0, &summaries)), ["a", "b"]);
    assert_eq!(paths(&below(1, &summaries)), ["a", "b"]);
}

#[test]
fn below_skips_a_container_that_was_not_read() {
    let summaries = HashMap::from([(0, summary(&[7], &["a"]))]);
    assert_eq!(paths(&below(0, &summaries)), ["a"]);
    assert_eq!(below(5, &summaries).len(), 0);
}
