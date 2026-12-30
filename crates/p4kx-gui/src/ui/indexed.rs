// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::collections::{Selection, Sort, State};

type Snapshot = Option<(u64, State<usize>)>;

pub(super) fn load(ui: &Ui, id: Id, revision: u64, count: usize) -> State<usize> {
    if let Some((version, state)) = ui.data_mut(|d| d.remove_temp::<Snapshot>(id).flatten())
        && version == revision
    {
        return state;
    }
    let mut state = State::new(Selection::Single);
    state.set_indexed(
        count,
        |key| key,
        move |key| (key < count).then_some(key),
        None,
    );
    state
}

pub(super) fn store(ui: &Ui, id: Id, revision: u64, state: State<usize>) {
    ui.data_mut(|data| data.insert_temp(id, Some((revision, state))));
}

/// Installs a permutation of dense zero-based keys with a constant-time reverse lookup.
pub(super) fn order(state: &mut State<usize>, keys: Vec<usize>, sort: Sort) {
    let mut reverse = vec![0; keys.len()];
    for (position, &key) in keys.iter().enumerate() {
        if let Some(slot) = reverse.get_mut(key) {
            *slot = position;
        }
    }
    state.set_indexed(
        keys.len(),
        move |index| keys.get(index).copied().unwrap_or(usize::MAX),
        move |key| reverse.get(key).copied(),
        Some(sort),
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use egui_kittest::Harness;
    use flieder_egui::collections::{Collection, Column, Direction};

    use super::*;

    #[test]
    fn a_million_rows_keep_the_selected_key_after_reordering() {
        const ROWS: usize = 1_000_000;
        const LAST: usize = ROWS - 1;
        let mut state = State::new(Selection::Multiple);
        let forward = Arc::new(AtomicUsize::new(0));
        let reverse = Arc::new(AtomicUsize::new(0));
        let reads = Arc::clone(&forward);
        let lookups = Arc::clone(&reverse);
        state.set_indexed(
            ROWS,
            move |at| {
                reads.fetch_add(1, Ordering::Relaxed);
                at
            },
            move |key| {
                lookups.fetch_add(1, Ordering::Relaxed);
                (key < ROWS).then_some(key)
            },
            None,
        );
        state.set_selected(LAST, true);
        assert!(state.focus(LAST));
        let mut host = Harness::builder().with_size([640.0, 400.0]).build_ui_state(
            |ui, model: &mut (State<usize>, usize)| {
                let _ = Collection::table(
                    Id::unique("rows"),
                    "Schema",
                    &[Column::new("Key").numeric()],
                )
                .show(ui, &mut model.0, |key, _| {
                    model.1 += 1;
                    key.to_string()
                });
            },
            (state, 0),
        );
        host.run();
        let reads = forward.load(Ordering::Relaxed);
        let lookups = reverse.load(Ordering::Relaxed);
        let cells = host.state().1;
        let keys: Vec<_> = (0..ROWS).rev().collect();
        assert!(
            cells > 0 && cells < ROWS / 1000 && reads < ROWS / 1000 && lookups < ROWS / 1000,
            "cells={cells}, forward={reads}, reverse={lookups}"
        );
        let state = &mut host.state_mut().0;
        order(
            state,
            keys,
            Sort {
                column: 0,
                direction: Direction::Descending,
            },
        );
        assert_eq!(state.current(), Some(LAST));
        assert!(state.is_selected(LAST));
        assert_eq!(
            state.range(LAST, LAST - 1).collect::<Vec<_>>(),
            [LAST, LAST - 1]
        );
    }
}
