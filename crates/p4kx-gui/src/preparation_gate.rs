// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Mutual exclusion between abandoning preparation and starting output.

use std::sync::{Mutex, PoisonError};

/// Whether a worker may still start the part of the export that requires cleanup.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Gate {
    #[default]
    Preparing,
    GivenUp,
    CommittedToFinish,
}

/// A worker may only start output if the window still owns its result.
#[derive(Debug, Default)]
pub(crate) struct PreparationGate {
    gate: Mutex<Gate>,
}

impl PreparationGate {
    /// Ends preparation unless the window has already abandoned this run.
    pub(crate) fn finish_preparation(&self) -> bool {
        let mut gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        if *gate == Gate::GivenUp {
            return false;
        }
        *gate = Gate::CommittedToFinish;
        true
    }

    /// Prevents output and returns whether the window can stop waiting.
    pub(crate) fn give_up(&self) -> bool {
        let mut gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        if *gate == Gate::CommittedToFinish {
            return false;
        }
        *gate = Gate::GivenUp;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::PreparationGate;

    #[test]
    fn an_abandoned_run_cannot_start_output() {
        let gate = PreparationGate::default();

        let given_up = gate.give_up();

        assert!(given_up);
        assert!(!gate.finish_preparation());
    }

    #[test]
    fn a_run_past_preparation_is_not_given_up() {
        let gate = PreparationGate::default();

        let left = gate.finish_preparation();

        assert!(left, "preparation ended");
        assert!(!gate.give_up(), "the run is waited for");
    }
}
