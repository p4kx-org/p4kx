// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use p4kx_export::{CancelToken, CatalogPublicationMode, ExportHealth};
use p4kx_extraction::{ProvenanceMode, SourceInventory};

use super::refusal::Refusal;
use super::run::Run;
use super::{
    BasetoolExportSummary, CatalogExportOptions, CatalogExportProgress, CatalogExportSummary,
    CatalogProfile, Shared,
};
use crate::EntryIndex;
use crate::model::describe;

/// Where a catalog stands.
#[derive(Debug, Clone, Copy)]
pub enum CatalogExportStatus<'a> {
    /// The catalog is being created; the progress so far.
    Running(CatalogExportProgress),
    /// The P4KX catalog file was written.
    Finished(&'a CatalogExportSummary),
    /// The Basetool catalog file was written.
    BasetoolFinished(&'a BasetoolExportSummary),
    /// The catalog was cancelled; no file was written.
    Cancelled,
    /// The chosen file is the open Archive; nothing was written.
    IsArchive,
    /// The chosen file ends in `.gz`, which is not written; nothing was written.
    GzipNotSupported,
    /// The chosen file of a Basetool catalog does not end in `.json.zst`; nothing was written.
    NotJsonZst,
    /// Selected data could not be read or projected; normal publication wrote nothing.
    Incomplete(&'a ExportHealth),
    /// The Basetool catalog failed a publication check, for the reason given; nothing was
    /// written.
    Refused(&'a str),
    /// The catalog could not be created, for the reason given, or it stopped without a result.
    Failed(Option<&'a str>),
}

/// How a catalog thread ended.
pub(super) enum Outcome {
    Written(Box<CatalogExportSummary>),
    WrittenBasetool(BasetoolExportSummary),
    Incomplete(Refusal),
    Refused(String),
    Cancelled,
    IsArchive,
    Failed(String),
}

#[derive(Debug)]
enum State {
    Running(Receiver<Outcome>),
    Finished(Box<CatalogExportSummary>),
    BasetoolFinished(BasetoolExportSummary),
    Cancelled,
    IsArchive,
    GzipNotSupported,
    NotJsonZst,
    Incomplete(Refusal),
    Refused(String),
    Failed(Option<String>),
}

/// A catalog created on a background thread, or its outcome.
#[derive(Debug)]
pub struct CatalogExport {
    id: u64,
    file: PathBuf,
    shown: String,
    cancel: CancelToken,
    shared: Arc<Shared>,
    profile: CatalogProfile,
    state: State,
}

impl CatalogExport {
    fn new(
        file: PathBuf,
        cancel: CancelToken,
        shared: Arc<Shared>,
        state: State,
        profile: CatalogProfile,
    ) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            shown: file.display().to_string(),
            file,
            cancel,
            shared,
            profile,
            state,
        }
    }

    /// Returns the number that tells this catalog apart from every other one of the process.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Returns the catalog file chosen.
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Returns the catalog file chosen as the windows show it.
    #[must_use]
    pub fn shown_file(&self) -> &str {
        &self.shown
    }

    /// Returns the catalog this job writes.
    #[must_use]
    pub const fn profile(&self) -> CatalogProfile {
        self.profile
    }

    /// Returns the publication policy explicitly selected for this job; a Basetool catalog is
    /// published normally.
    #[must_use]
    pub const fn publication_mode(&self) -> CatalogPublicationMode {
        match self.profile {
            CatalogProfile::Standard(mode) => mode,
            CatalogProfile::Basetool => CatalogPublicationMode::Normal,
        }
    }

    /// Returns where the catalog stands.
    #[must_use]
    pub fn status(&self) -> CatalogExportStatus<'_> {
        match &self.state {
            State::Running(_) => CatalogExportStatus::Running(self.shared.progress()),
            State::Finished(summary) => CatalogExportStatus::Finished(summary),
            State::BasetoolFinished(summary) => CatalogExportStatus::BasetoolFinished(summary),
            State::Cancelled => CatalogExportStatus::Cancelled,
            State::IsArchive => CatalogExportStatus::IsArchive,
            State::GzipNotSupported => CatalogExportStatus::GzipNotSupported,
            State::NotJsonZst => CatalogExportStatus::NotJsonZst,
            State::Incomplete(report) => CatalogExportStatus::Incomplete(report.health()),
            State::Refused(reason) => CatalogExportStatus::Refused(reason),
            State::Failed(reason) => CatalogExportStatus::Failed(reason.as_deref()),
        }
    }

    /// Borrows the immutable inventory retained by a completed or refused P4KX catalog.
    #[must_use]
    pub fn source_inventory(&self) -> Option<&SourceInventory> {
        match &self.state {
            State::Finished(summary) => Some(summary.summary().source_inventory()),
            State::Incomplete(report) => Some(report.inventory()),
            State::Running(_)
            | State::BasetoolFinished(_)
            | State::Cancelled
            | State::IsArchive
            | State::GzipNotSupported
            | State::NotJsonZst
            | State::Refused(_)
            | State::Failed(_) => None,
        }
    }

    /// Returns whether the catalog is still being created.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    /// Returns whether the catalog was asked to stop.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Asks the catalog to stop; no file is written then.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Takes the outcome once the catalog ended; returns whether it ended.
    pub(crate) fn poll(&mut self) -> bool {
        let State::Running(result) = &self.state else {
            return false;
        };
        self.state = match result.try_recv() {
            Ok(outcome) => ended(Some(outcome)),
            Err(TryRecvError::Empty) => return self.cancel.is_cancelled() && self.give_up(),
            Err(TryRecvError::Disconnected) => ended(None),
        };
        true
    }

    /// Cancels the catalog and waits until it ended, its temporary file removed.
    pub(crate) fn stop(&mut self) {
        self.cancel.cancel();
        if self.give_up() {
            return;
        }
        let State::Running(result) = &self.state else {
            return;
        };
        self.state = ended(result.recv().ok());
    }

    /// Ends a cancelled catalog at once while it still reads DataForge, which writes nothing;
    /// the thread finishes reading and keeps DataForge for the next export. Returns whether it
    /// ended.
    fn give_up(&mut self) -> bool {
        if !matches!(self.state, State::Running(_)) || !self.shared.gate.give_up() {
            return false;
        }
        self.state = State::Cancelled;
        true
    }
}

fn ended(outcome: Option<Outcome>) -> State {
    match outcome {
        Some(Outcome::Written(summary)) => State::Finished(summary),
        Some(Outcome::WrittenBasetool(summary)) => State::BasetoolFinished(summary),
        Some(Outcome::Cancelled) => State::Cancelled,
        Some(Outcome::IsArchive) => State::IsArchive,
        Some(Outcome::Incomplete(report)) => State::Incomplete(report),
        Some(Outcome::Refused(reason)) => State::Refused(reason),
        Some(Outcome::Failed(reason)) => State::Failed(Some(reason)),
        None => State::Failed(None),
    }
}

/// Creates the P4KX catalog of the Archive of `index` into `file` on a background thread,
/// reading DataForge into the cache of `index` unless it holds it already, and calls `wake` from
/// that thread once the catalog ended.
pub(crate) fn start(
    index: &Arc<EntryIndex>,
    file: PathBuf,
    options: CatalogExportOptions,
    provenance_mode: ProvenanceMode,
    wake: impl Fn() + Send + 'static,
    #[cfg(feature = "test-hooks")] pause: crate::hold::Pause,
) -> CatalogExport {
    let profile = CatalogProfile::Standard(options.publication_mode);
    let run = Run::new(
        index,
        file,
        #[cfg(feature = "test-hooks")]
        pause,
    );
    spawn(run, profile, wake, move |run| {
        run.standard(&options, provenance_mode)
    })
}

/// Creates the reduced Basetool catalog of the Archive of `index` into `file` on a background
/// thread, sharing the DataForge cache of `index` like [`start`], and calls `wake` from that
/// thread once the catalog ended.
pub(crate) fn start_basetool(
    index: &Arc<EntryIndex>,
    file: PathBuf,
    wake: impl Fn() + Send + 'static,
    #[cfg(feature = "test-hooks")] pause: crate::hold::Pause,
) -> CatalogExport {
    let run = Run::new(
        index,
        file,
        #[cfg(feature = "test-hooks")]
        pause,
    );
    spawn(run, CatalogProfile::Basetool, wake, Run::basetool)
}

fn spawn(
    run: Run,
    profile: CatalogProfile,
    wake: impl Fn() + Send + 'static,
    body: impl FnOnce(&Run) -> Outcome + Send + 'static,
) -> CatalogExport {
    let (sender, result) = mpsc::channel();
    let (file, cancel, shared) = (
        run.file.clone(),
        run.cancel.clone(),
        Arc::clone(&run.shared),
    );
    let spawned = thread::Builder::new()
        .name("p4kx-catalog".to_owned())
        .spawn(move || {
            if sender.send(body(&run)).is_ok() {
                wake();
            }
        });
    let state = match spawned {
        Ok(_handle) => State::Running(result),
        Err(error) => State::Failed(Some(describe(&error))),
    };
    CatalogExport::new(file, cancel, shared, state, profile)
}

/// Returns the outcome of a catalog refused because `file` is the open Archive.
pub(crate) fn refused(file: PathBuf, profile: CatalogProfile) -> CatalogExport {
    ended_before_start(file, State::IsArchive, profile)
}

/// Returns the outcome of a P4KX catalog refused because `file` ends in `.gz`.
pub(crate) fn refused_gzip(file: PathBuf, mode: CatalogPublicationMode) -> CatalogExport {
    ended_before_start(
        file,
        State::GzipNotSupported,
        CatalogProfile::Standard(mode),
    )
}

/// Returns the outcome of a Basetool catalog refused because `file` does not end in `.json.zst`.
pub(crate) fn refused_name(file: PathBuf) -> CatalogExport {
    ended_before_start(file, State::NotJsonZst, CatalogProfile::Basetool)
}

fn ended_before_start(file: PathBuf, state: State, profile: CatalogProfile) -> CatalogExport {
    CatalogExport::new(file, CancelToken::new(), Arc::default(), state, profile)
}
