// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::PieceError;

/// Counts fully resolved candidates in the immutable generator traversal.
#[derive(Default)]
pub(crate) struct CandidateCursor {
    prefix: usize,
    completed: usize,
}

impl CandidateCursor {
    pub(crate) const fn resume(&mut self) {
        self.prefix = self.completed;
        self.completed = 0;
    }

    pub(crate) const fn is_partial(&self) -> bool {
        self.prefix != 0
    }

    #[cfg(test)]
    pub(crate) const fn resolved(&self) -> usize {
        self.completed.saturating_sub(self.prefix)
    }

    pub(super) fn visit(
        &mut self,
        read: impl FnOnce() -> Result<usize, PieceError>,
    ) -> Result<usize, PieceError> {
        let skipped = if self.completed < self.prefix {
            0
        } else {
            read()?
        };
        self.completed += 1;
        Ok(skipped)
    }
}
