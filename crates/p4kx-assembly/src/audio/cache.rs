// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::OnceLock;

use p4kx_archive::Archive;
use p4kx_extraction::{CancelToken, EvidenceMode};

use super::AudioIndex;

/// The audio of one open Archive: its [`AudioIndex`] is built on the first use and kept, or is
/// one the caller built and keeps.
#[derive(Debug)]
pub struct ArchiveAudio<'a> {
    archive: &'a Archive,
    mode: EvidenceMode,
    index: OnceLock<AudioIndex>,
    shared: Option<&'a AudioIndex>,
}

impl<'a> ArchiveAudio<'a> {
    /// Reads audio from `archive`; nothing is read before the first [`index`](Self::index).
    #[must_use]
    pub const fn new(archive: &'a Archive) -> Self {
        Self::with_evidence(archive, EvidenceMode::Checked)
    }

    /// Keeps one lazy index under the chosen source evidence policy.
    #[must_use]
    pub const fn with_evidence(archive: &'a Archive, mode: EvidenceMode) -> Self {
        Self {
            mode,
            archive,
            index: OnceLock::new(),
            shared: None,
        }
    }

    /// Reads audio from `archive` with `index`, which the caller built from that Archive with
    /// [`AudioIndex::build`] and keeps, so that it is not built again.
    #[must_use]
    pub const fn with_index(archive: &'a Archive, index: &'a AudioIndex) -> Self {
        Self {
            mode: index.evidence_mode(),
            archive,
            index: OnceLock::new(),
            shared: Some(index),
        }
    }

    /// Returns the Archive.
    #[must_use]
    pub const fn archive(&self) -> &'a Archive {
        self.archive
    }

    /// Returns the audio index, building it on the first call; later calls, from any thread,
    /// return the same index. Callers racing the first call may each build one; the first
    /// stored wins and the others are dropped.
    pub fn index(&self) -> &AudioIndex {
        if let Some(index) = self.cached_index() {
            return index;
        }
        let built = AudioIndex::build_with_evidence(self.archive, self.mode);
        self.index.get_or_init(|| built)
    }

    /// Returns the index, or stops and returns `None` when the caller cancels.
    ///
    /// A cancelled build is discarded so the next call can build the complete index.
    #[must_use]
    pub fn index_until(&self, cancel: &CancelToken) -> Option<&AudioIndex> {
        if cancel.is_cancelled() {
            return None;
        }
        let index = if let Some(index) = self.cached_index() {
            index
        } else {
            let built = AudioIndex::read(self.archive, cancel, self.mode)?;
            if cancel.is_cancelled() {
                return None;
            }
            self.index.get_or_init(|| built)
        };
        (!cancel.is_cancelled()).then_some(index)
    }

    fn cached_index(&self) -> Option<&AudioIndex> {
        self.shared.or_else(|| self.index.get())
    }
}
