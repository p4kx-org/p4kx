// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::io::{self, BufWriter, Seek as _, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{ArchiveWatch, CancelToken, Guid, Language, ProvenanceMode};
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
    /// Select a language by code or archive folder. Repeat for multiple languages.
    /// Defaults to all supported languages, including those absent from the Archive.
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
    ) -> Result<u8>,
) -> Result<ExitCode> {
    require_markers(mode)?;
    stage_localized(args, compact, stage)
}

pub(super) fn stage_localized(
    args: &LocalizedRecordArgs,
    compact: bool,
    stage: impl FnOnce(
        &CatalogQuerySession<'_>,
        CatalogRecordSelection,
        &CancelToken,
        &mut StagedJson,
    ) -> Result<u8>,
) -> Result<ExitCode> {
    let archive = key::open(&args.records.archive)?;
    let cancel = extract::cancel_on_interrupt()?;
    let session = CatalogQuerySession::open(&archive, args.languages(), Some(&cancel))
        .map_err(catalog_input::into_anyhow)?;
    let mut output = StagedJson::new(compact)?;
    let status = stage(&session, args.records.selection(), &cancel, &mut output)?;
    drop(session);
    let watch = ArchiveWatch::new(&archive);
    drop(archive);
    output.publish_checked(&watch, &cancel, &mut io::stdout().lock())?;
    Ok(ExitCode::from(status))
}

#[derive(Debug, Error)]
#[error("this query does not support full provenance. Use markers-only for checked output")]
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

    pub(crate) fn publish(self) -> Result<ExitCode> {
        self.copy_to(&mut io::stdout().lock(), || Ok(()))?;
        Ok(ExitCode::from(exit::SUCCESS))
    }

    pub(super) fn publish_checked(
        self,
        watch: &ArchiveWatch,
        cancel: &CancelToken,
        stdout: &mut impl Write,
    ) -> Result<()> {
        self.copy_to(stdout, || {
            watch.check()?;
            if cancel.is_cancelled() {
                return Err(CatalogError::Cancelled.into());
            }
            Ok(())
        })
    }

    fn copy_to(self, stdout: &mut impl Write, check: impl FnOnce() -> Result<()>) -> Result<()> {
        let mut writer = self.bytes;
        writeln!(writer)?;
        let mut bytes = writer
            .into_inner()
            .map_err(io::IntoInnerError::into_error)?;
        bytes.rewind()?;
        check()?;
        io::copy(&mut bytes, stdout)?;
        stdout.flush()?;
        Ok(())
    }
}

pub(super) struct Rows<'out> {
    output: &'out mut StagedJson,
    newline: &'static str,
    first: bool,
}

impl<'out> Rows<'out> {
    pub(super) fn start(output: &'out mut StagedJson) -> Result<Self> {
        let newline = if output.compact() { "" } else { "\n" };
        write!(output, "{{\"rows\":[{newline}")?;
        Ok(Self {
            output,
            newline,
            first: true,
        })
    }

    pub(super) fn push(&mut self, row: &impl Serialize) -> Result<()> {
        if !self.first {
            write!(self.output, ",{}", self.newline)?;
        }
        self.first = false;
        self.output.write(row)
    }

    pub(super) fn finish(self, summary: &impl Serialize) -> Result<()> {
        let newline = self.newline;
        write!(self.output, "{newline}],{newline}\"summary\":")?;
        self.output.write(summary)?;
        self.output.write_all(b"}")?;
        Ok(())
    }
}

pub(super) fn visitor_error(error: anyhow::Error) -> anyhow::Error {
    match error.downcast::<CatalogError>() {
        Ok(error) => catalog_input::into_anyhow(error),
        Err(error) => error,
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

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::BufWriter;

    use super::{Rows, StagedJson};

    #[test]
    fn unwritable_stage_refuses_rows() -> anyhow::Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let mut output = StagedJson {
            bytes: BufWriter::with_capacity(0, File::open(file.path())?),
            compact: true,
        };
        assert!(
            Rows::start(&mut output).is_err(),
            "opening the JSON envelope must propagate write errors"
        );
        Ok(())
    }
}
