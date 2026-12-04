// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use crate::ndjson_output::Output;
use p4kx_extraction::{
    CancelToken, ConflictPolicy, DataForge, ExtractionError, ObservedTagTree, Record,
    RecordExportError, RecordExportOptions, RecordFailure, RecordLocalization, RecordStreamInput,
};
use rayon::prelude::{ParallelIterator as _, ParallelSlice as _};

use crate::line_writer::LineWriter;
use crate::record_summary::RecordExportReceipt;
use crate::{NDJSON_FILE, RecordExportSummary, RecordForm};

const BATCH_LEN: usize = 4096;
const BATCH_BYTES: usize = 64 << 20;
const PART_LEN: usize = 64;
const READ_BUFFER_LEN: usize = 64 << 10;

#[path = "record_stream_part.rs"]
mod part;
use part::{Line, Part, Scratch};

#[derive(Clone, Copy)]
pub(crate) struct StreamEvidence<'input, 'database, 'locale> {
    pub(crate) input: RecordStreamInput<'input, 'database>,
    pub(crate) locale: Option<&'locale RecordLocalization<'locale>>,
    pub(crate) tags: Option<&'locale ObservedTagTree>,
}

/// Writes a single-file form of a Record export, see [`crate::write_record_export`].
pub(crate) fn write(
    forge: &DataForge<'_>,
    records: &[Record<'_>],
    form: RecordForm,
    target: &Path,
    options: &RecordExportOptions<'_>,
    retain_receipt: bool,
    original: Option<StreamEvidence<'_, '_, '_>>,
) -> RecordExportSummary {
    let mut summary = RecordExportSummary {
        form,
        receipt: retain_receipt.then(RecordExportReceipt::default),
        ..RecordExportSummary::default()
    };
    let lines = ordered_lines(forge, records, &mut summary);
    let foreign = summary.failures.len();
    if options.cancel.is_some_and(CancelToken::is_cancelled) {
        summary.cancelled = lines.len();
        return summary;
    }
    if let Err(error) = run(&lines, target, options, &mut summary, original) {
        discard(&mut summary);
        if matches!(&error, ExtractionError::Installation(cause) if cause.is_cancelled()) {
            summary.cancelled = lines
                .len()
                .saturating_sub(summary.failures.len().saturating_sub(foreign));
        } else {
            summary.error = Some(error);
        }
    }
    summary
}

fn run(
    lines: &[Line<'_, '_>],
    target: &Path,
    options: &RecordExportOptions<'_>,
    summary: &mut RecordExportSummary,
    original: Option<StreamEvidence<'_, '_, '_>>,
) -> Result<(), ExtractionError> {
    p4kx_extraction::check_protected_output(target, options.protection, options.cancel)?;
    let file = summary.form.file().unwrap_or(NDJSON_FILE);
    let destination = target.join(file);
    let existing = existing_file(&destination)?;
    if existing.is_some() && options.policy == ConflictPolicy::Skip {
        summary.skipped.push(file.to_owned());
        return Ok(());
    }
    let mut output = Output::create(target, options, original.map(|binding| binding.input))?;
    let result = write_output(
        lines,
        &mut output,
        &destination,
        existing,
        options,
        summary,
        original,
    );
    output.complete(result, options.cancel)
}

fn write_output<'input>(
    lines: &[Line<'_, '_>],
    output: &mut Output<'input>,
    destination: &Path,
    existing: Option<u64>,
    options: &RecordExportOptions<'_>,
    summary: &mut RecordExportSummary,
    original: Option<StreamEvidence<'input, '_, '_>>,
) -> Result<(), ExtractionError> {
    let file = summary.form.file().unwrap_or(NDJSON_FILE);
    let mut header = Vec::new();
    LineWriter::new(summary.form)
        .header(options.texts.is_some(), &mut header)
        .and_then(|()| output.append(&header))
        .map_err(|error| write_error(destination, error))?;
    if !stream(lines, output, destination, options, summary, original)? {
        return Ok(());
    }
    let kept = match existing {
        Some(len) if options.policy == ConflictPolicy::IfChanged && len == output.len => {
            file_crc(destination)? == output.crc
        }
        _ => false,
    };
    if kept {
        summary.skipped.push(file.to_owned());
        summary.written = 0;
        summary.clear_receipt();
        return Ok(());
    }
    if let Some(committed) =
        output.persist_record_stream(destination, existing.is_some(), options)?
    {
        summary.origin_receipts.extend(committed.companion);
        summary.origin_failures.extend(committed.origin_failure);
    } else {
        summary.skipped.push(file.to_owned());
        discard(summary);
    }
    Ok(())
}

/// Streams Records in path order and returns false on cancellation.
fn stream<'input>(
    mut lines: &[Line<'_, '_>],
    output: &mut Output<'input>,
    destination: &Path,
    options: &RecordExportOptions<'_>,
    summary: &mut RecordExportSummary,
    original: Option<StreamEvidence<'input, '_, '_>>,
) -> Result<bool, ExtractionError> {
    let selected = lines.len();
    let foreign = summary.failures.len();
    let mut observed = original.map(|evidence| (evidence, Scratch::new(summary.form)));
    // The observed batch only defines reference groups. Plain batches hold rendered payloads.
    let mut batch_len = if original.is_some() {
        BATCH_LEN
    } else {
        PART_LEN
    };
    while !lines.is_empty() && !options.cancel.is_some_and(CancelToken::is_cancelled) {
        let (batch, rest) = lines.split_at(batch_len.min(lines.len()));
        lines = rest;
        let start = output.len;
        match &mut observed {
            Some((evidence, scratch)) => {
                stream_observed(batch, output, options, summary, *evidence, scratch)
            }
            None => stream_plain(batch, output, options, summary),
        }
        .map_err(|error| write_error(destination, error))?;
        let bytes = usize::try_from(output.len.saturating_sub(start)).unwrap_or(usize::MAX);
        let estimate = next_batch_len(batch.len(), bytes);
        batch_len = if original.is_some() {
            estimate.max(PART_LEN)
        } else {
            estimate.min(PART_LEN.saturating_mul(rayon::current_num_threads()))
        };
    }
    if options.cancel.is_some_and(CancelToken::is_cancelled) {
        discard(summary);
        summary.cancelled = selected.saturating_sub(summary.failures.len().saturating_sub(foreign));
        return Ok(false);
    }
    Ok(true)
}

fn stream_plain(
    batch: &[Line<'_, '_>],
    output: &mut Output<'_>,
    options: &RecordExportOptions<'_>,
    summary: &mut RecordExportSummary,
) -> io::Result<()> {
    let form = summary.form;
    let retain_receipt = summary.receipt.is_some();
    let parts: Vec<_> = batch
        .par_chunks(PART_LEN)
        .map_init(
            || Scratch::new(form),
            |scratch, lines| scratch.write_part(lines, options, form, retain_receipt),
        )
        .collect();
    for part in parts {
        for (_, error) in &part.failures {
            check_record_error(form, error)?;
        }
        output.append(&part.bytes)?;
        part.account(summary);
    }
    Ok(())
}

fn stream_observed<'input, 'forge>(
    batch: &[Line<'_, 'forge>],
    output: &mut Output<'input>,
    options: &RecordExportOptions<'_>,
    summary: &mut RecordExportSummary,
    original: StreamEvidence<'input, '_, '_>,
    scratch: &mut Scratch<'forge>,
) -> io::Result<()> {
    // Keep reference groups independent of the lifetime of each positioned Record.
    for lines in batch.chunks(PART_LEN) {
        let mut part = Part::new(summary.receipt.is_some());
        for line in lines {
            if options.cancel.is_some_and(CancelToken::is_cancelled) {
                part.account(summary);
                return Ok(());
            }
            part.bytes.clear();
            let result = scratch.observe(line.record, summary.form, original, &mut part.bytes);
            if let Some(progress) = options.progress {
                progress();
            }
            match result {
                Ok((row, errors)) => {
                    output.append_observed(&part.bytes, row)?;
                    part.written(line.record, errors, 0);
                }
                Err(error) => {
                    check_record_error(summary.form, &error)?;
                    part.failed(line.record, error, 0);
                }
            }
            if part.bytes.capacity() > BATCH_BYTES {
                part.bytes = Vec::new();
                *scratch = Scratch::new(summary.form);
            }
        }
        output.finish_part()?;
        part.account(summary);
    }
    Ok(())
}

fn check_record_error(form: RecordForm, error: &RecordExportError) -> io::Result<()> {
    if form == RecordForm::FlatCsvStrict
        && let RecordExportError::Write(ExtractionError::Write { source, .. }) = error
        && source.kind() == io::ErrorKind::InvalidData
    {
        return Err(io::Error::new(source.kind(), source.to_string()));
    }
    Ok(())
}

/// Returns how many Records the next batch takes after `len` Records gave `bytes`.
fn next_batch_len(len: usize, bytes: usize) -> usize {
    len.saturating_mul(BATCH_BYTES)
        .checked_div(bytes)
        .unwrap_or(BATCH_LEN)
        .clamp(1, BATCH_LEN)
}

/// Forgets the Records counted as written, since the file is not put in place.
fn discard(summary: &mut RecordExportSummary) {
    summary.written = 0;
    summary.error_values = 0;
    summary.records_with_errors = 0;
    summary.clear_receipt();
}

/// Returns the selected Records of `forge` in Record order ([`DataForge::path_order`]), each once,
/// with those whose record path cannot be read last in definition order; Records of another
/// DataForge become failures.
fn ordered_lines<'r, 'f>(
    forge: &DataForge<'_>,
    records: &'r [Record<'f>],
    summary: &mut RecordExportSummary,
) -> Vec<Line<'r, 'f>> {
    let mut selected: Vec<Option<&'r Record<'f>>> = vec![None; forge.record_count()];
    for record in records {
        match selected.get_mut(record.index() as usize) {
            Some(slot) if record.is_from(forge) => *slot = Some(record),
            _ => summary
                .failures
                .push(failure(record, RecordExportError::OtherDataForge)),
        }
    }
    let mut lines: Vec<Line<'r, 'f>> = forge
        .path_order()
        .iter()
        .filter_map(|index| selected.get_mut(*index as usize).and_then(Option::take))
        .map(|record| Line { record })
        .collect();
    lines.extend(selected.into_iter().flatten().map(|record| Line { record }));
    lines
}

/// Returns the size of the file at `path`, or `None` when there is none; a folder or link there
/// is an error.
fn existing_file(path: &Path) -> Result<Option<u64>, ExtractionError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata.len())),
        Ok(_) => Err(write_error(
            path,
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a folder or link is in the way",
            ),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(read_existing_error(path, source)),
    }
}

fn file_crc(path: &Path) -> Result<u32, ExtractionError> {
    let mut buffer = vec![0; READ_BUFFER_LEN];
    let mut file = File::open(path).map_err(|source| read_existing_error(path, source))?;
    let mut crc = 0;
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(crc),
            Ok(count) => crc = crc32c::crc32c_append(crc, buffer.get(..count).unwrap_or_default()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(source) => return Err(read_existing_error(path, source)),
        }
    }
}

fn failure(record: &Record<'_>, error: RecordExportError) -> RecordFailure {
    RecordFailure::new(
        record.guid(),
        record.record_path().unwrap_or_default().to_owned(),
        error,
    )
}

fn write_error(path: &Path, source: io::Error) -> ExtractionError {
    ExtractionError::Write {
        path: path.to_path_buf(),
        source,
    }
}

fn read_existing_error(path: &Path, source: io::Error) -> ExtractionError {
    ExtractionError::ReadExisting {
        path: path.to_path_buf(),
        source,
    }
}
