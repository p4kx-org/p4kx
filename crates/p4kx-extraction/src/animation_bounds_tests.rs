// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{AnimationBounds, within};

const BOUNDS: AnimationBounds = AnimationBounds {
    files: 2,
    bytes: 10,
};

#[test]
fn sizes_within_both_bounds_pass() {
    assert!(within(&BOUNDS, [4, 6].into_iter()), "at both bounds");
}

#[test]
fn too_many_files_or_bytes_fail() {
    assert!(!within(&BOUNDS, [1, 1, 1].into_iter()), "three files");
    assert!(!within(&BOUNDS, [5, 6].into_iter()), "eleven bytes");
}

#[test]
fn a_sum_that_overflows_fails_instead_of_wrapping() {
    let huge = AnimationBounds {
        files: 2,
        bytes: u64::MAX,
    };
    assert!(!within(&huge, [u64::MAX, 1].into_iter()), "overflow");
}
