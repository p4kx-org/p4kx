// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The steps every catalog thread takes before and after its producer runs.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use p4kx_export::{CancelToken, CatalogError, CatalogFile};
use p4kx_extraction::{Archive, ArchiveWriteProtection, is_same_file};

use super::job::Outcome;
use super::{CatalogExportStage, Shared};
use crate::EntryIndex;
use crate::forge_cache::{ForgeSource, ReadFailure};
use crate::model::describe;

/// The inputs of one catalog thread.
pub(super) struct Run {
    pub(super) index: Arc<EntryIndex>,
    pub(super) file: PathBuf,
    pub(super) cancel: CancelToken,
    pub(super) shared: Arc<Shared>,
    #[cfg(feature = "test-hooks")]
    pause: crate::hold::Pause,
}

/// The Archive and its decoded DataForge, read for building.
pub(super) struct Source<'run> {
    pub(super) archive: &'run Archive,
    pub(super) forge: Arc<ForgeSource>,
    pub(super) protection: ArchiveWriteProtection,
}

impl Run {
    pub(super) fn new(
        index: &Arc<EntryIndex>,
        file: PathBuf,
        #[cfg(feature = "test-hooks")] pause: crate::hold::Pause,
    ) -> Self {
        Self {
            index: Arc::clone(index),
            file,
            cancel: CancelToken::new(),
            shared: Arc::default(),
            #[cfg(feature = "test-hooks")]
            pause,
        }
    }

    /// Reads DataForge into the cache of the index unless it holds it already, then enters
    /// building with the write protection of the Archive.
    ///
    /// # Errors
    ///
    /// Returns the outcome that ends the run: the chosen file is the Archive, the run was given
    /// up or cancelled, or a step failed.
    pub(super) fn read(&self) -> Result<Source<'_>, Outcome> {
        if is_same_file(&self.file, self.index.path()) {
            return Err(Outcome::IsArchive);
        }
        let archive = self
            .index
            .entries_archive()
            .map_err(|error| Outcome::Failed(error.to_string()))?;
        let forge = self
            .index
            .forge()
            .read(&self.index, || {})
            .map_err(|failure| Outcome::Failed(ReadFailure::into_reason(failure)))?;
        if self.cancel.is_cancelled() {
            return Err(Outcome::Cancelled);
        }
        self.shared.enter(CatalogExportStage::Building);
        #[cfg(feature = "test-hooks")]
        self.pause.wait(|| false);
        let protection =
            ArchiveWriteProtection::new(archive.path(), self.cancel.flag()).map_err(|error| {
                if error.is_cancelled() {
                    Outcome::Cancelled
                } else {
                    Outcome::Failed(describe(&error))
                }
            })?;
        Ok(Source {
            archive,
            forge,
            protection,
        })
    }

    /// Creates the protected temporary file of the catalog, entering the write step.
    pub(super) fn create<'run>(
        &'run self,
        protection: &'run ArchiveWriteProtection,
    ) -> io::Result<CatalogFile<'run>> {
        if !self.shared.gate.finish_preparation() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        self.shared.enter(CatalogExportStage::Writing);
        CatalogFile::create_protected(&self.file, protection, &self.cancel)
    }

    /// Replaces the chosen file with the written one unless the Archive changed.
    ///
    /// # Errors
    ///
    /// Returns the outcome of a cancelled or failed commit.
    pub(super) fn commit(&self, file: CatalogFile<'_>) -> Result<(), Outcome> {
        match file.commit_if_current(self.index.watch()) {
            Ok(()) => Ok(()),
            Err(CatalogError::Cancelled) => Err(Outcome::Cancelled),
            Err(error) => Err(Outcome::Failed(describe(&error))),
        }
    }
}
