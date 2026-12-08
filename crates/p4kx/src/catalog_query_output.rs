// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::io::{self, BufWriter, Seek as _, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{CancelToken, Guid, Language, ProvenanceMode};
use serde::Serialize;
use thiserror::Error;

use crate::{catalog_input, exit, extract, key};

#[derive(Debug, Args)]
pub(crate) struct RecordArgs {
    /// Path of the Data.p4k Archive.
    pub(crate) archive: PathBuf,
    /// Select a single physical source record by index.
    #[arg(long, conflicts_with = "guid")]
    record_index: Option<u32>,
    /// Select all matching source records with this GUID.
    #[arg(long)]
    guid: Option<Guid>,
}

impl RecordArgs {
    pub(crate) fn selection(&self) -> CatalogRecordSelection {
        self.record_index
            .map(CatalogRecordSelection::RecordIndex)
            .or_else(|| self.guid.map(CatalogRecordSelection::Guid))
            .unwrap_or(CatalogRecordSelection::All)
    }
}

#[derive(Debug, Args)]
pub(crate) struct LocalizedRecordArgs {
    #[command(flatten)]
    records: RecordArgs,
    /// Select a language by code or archive folder. Repeat for multiple languages. Defaults to all available languages.
    #[arg(long, alias = "lang", value_name = "LANGUAGE")]
    language: Vec<Language>,
}

impl LocalizedRecordArgs {
    fn languages(&self) -> CatalogLanguageSelection<'_> {
        if self.language.is_empty() {
            CatalogLanguageSelection::AllAvailable
        } else {
            CatalogLanguageSelection::Selected(&self.language)
        }
    }
}

pub(super) fn run_localized(
    args: &LocalizedRecordArgs,
    compact: bool,
    mode: ProvenanceMode,
    stage: impl FnOnce(
        &CatalogQuerySession<'_>,
        CatalogRecordSelection,
        &CancelToken,
        &mut StagedJson,
    ) -> Result<()>,
) -> Result<ExitCode> {
    require_markers(mode)?;
    let archive = key::open(&args.records.archive)?;
    let cancel = extract::cancel_on_interrupt()?;
    let session = CatalogQuerySession::open(&archive, args.languages(), Some(&cancel))
        .map_err(catalog_input::into_anyhow)?;
    let mut output = StagedJson::new(compact)?;
    stage(&session, args.records.selection(), &cancel, &mut output)?;
    output.publish()
}

#[derive(Debug, Error)]
#[error("this query supports only the markers-only provenance profile")]
pub(crate) struct InvalidProvenance;

pub(crate) fn require_markers(mode: ProvenanceMode) -> Result<()> {
    match mode {
        ProvenanceMode::MarkersOnly => Ok(()),
        _ => Err(InvalidProvenance.into()),
    }
}

/// Buffers a query response on disk until the final archive check succeeds.
pub(crate) struct StagedJson {
    bytes: BufWriter<File>,
    compact: bool,
}

impl StagedJson {
    pub(crate) fn new(compact: bool) -> Result<Self> {
        Ok(Self {
            bytes: BufWriter::new(tempfile::tempfile()?),
            compact,
        })
    }

    pub(crate) const fn compact(&self) -> bool {
        self.compact
    }

    pub(crate) fn write(&mut self, value: &impl Serialize) -> Result<()> {
        if self.compact() {
            serde_json::to_writer(&mut self.bytes, value)?;
        } else {
            serde_json::to_writer_pretty(&mut self.bytes, value)?;
        }
        Ok(())
    }

    pub(crate) fn publish(mut self) -> Result<ExitCode> {
        writeln!(self.bytes)?;
        let mut bytes = self
            .bytes
            .into_inner()
            .map_err(io::IntoInnerError::into_error)?;
        bytes.rewind()?;
        let mut stdout = io::stdout().lock();
        io::copy(&mut bytes, &mut stdout)?;
        stdout.flush()?;
        Ok(ExitCode::from(exit::SUCCESS))
    }
}

impl Write for StagedJson {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.bytes.flush()
    }
}
