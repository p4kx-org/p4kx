// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::Guid;

thread_local! {
    static LOOKUPS: RefCell<Option<Vec<Guid>>> = const { RefCell::new(None) };
}

pub(crate) fn lookup(guid: Guid) {
    LOOKUPS.with_borrow_mut(|current| {
        if let Some(keys) = current {
            keys.push(guid);
        }
    });
}

pub(crate) fn capture<T>(read: impl FnOnce() -> T) -> (T, Vec<Guid>) {
    LOOKUPS.set(Some(Vec::new()));
    let result = read();
    (result, LOOKUPS.take().unwrap_or_default())
}
