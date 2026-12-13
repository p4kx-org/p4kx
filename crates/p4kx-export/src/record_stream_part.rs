// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::PathBuf;

use p4kx_extraction::{
    ExtractionError, Record, RecordExportError, RecordExportOptions, RecordStreamRows, TreeBuilder,
};

use super::{StreamEvidence, failure};
use crate::line_writer::LineWriter;
use crate::record_summary::RecordExportReceipt;
use crate::{NDJSON_FILE, RecordExportSummary, RecordForm};

/// One selected Record, in the order of the file.
pub(super) struct Line<'r, 'f> {
    pub(super) record: &'r Record<'f>,
}

/// The lines of one part of a batch and what happened to its Records.
pub(super) struct Part<'r, 'f> {
    pub(super) bytes: Vec<u8>,
    written: usize,
    error_values: usize,
    records_with_errors: usize,
    pub(super) failures: Vec<(&'r Record<'f>, RecordExportError)>,
    receipt: Option<RecordExportReceipt>,
}

impl<'r, 'f> Part<'r, 'f> {
    pub(super) fn new(retain_receipt: bool) -> Self {
        Self {
            bytes: Vec::new(),
            written: 0,
            error_values: 0,
            records_with_errors: 0,
            failures: Vec::new(),
            receipt: retain_receipt.then(RecordExportReceipt::default),
        }
    }

    pub(super) fn written(&mut self, record: &Record<'_>, errors: usize, start: usize) {
        self.written += 1;
        self.error_values = self.error_values.saturating_add(errors);
        self.records_with_errors += usize::from(errors > 0);
        if let Some(receipt) = &mut self.receipt {
            let index = record.index();
            receipt.indices.push(index);
            if self.bytes.len() == start {
                receipt.rowless_indices.push(index);
            }
        }
    }

    pub(super) fn failed(
        &mut self,
        record: &'r Record<'f>,
        error: RecordExportError,
        start: usize,
    ) {
        self.bytes.truncate(start);
        self.failures.push((record, error));
    }

    pub(super) fn account(self, summary: &mut RecordExportSummary) {
        if let (Some(receipt), Some(part)) = (&mut summary.receipt, self.receipt) {
            receipt.indices.extend(part.indices);
            receipt.rowless_indices.extend(part.rowless_indices);
        }
        summary.written = summary.written.saturating_add(self.written);
        summary.error_values = summary.error_values.saturating_add(self.error_values);
        summary.records_with_errors = summary
            .records_with_errors
            .saturating_add(self.records_with_errors);
        summary.failures.extend(
            self.failures
                .into_iter()
                .map(|(record, error)| failure(record, error)),
        );
    }
}

pub(super) struct Scratch<'f> {
    trees: TreeBuilder<'f>,
    lines: LineWriter,
}

impl<'f> Scratch<'f> {
    pub(super) fn new(form: RecordForm) -> Self {
        Self {
            trees: TreeBuilder::new(),
            lines: LineWriter::new(form),
        }
    }

    pub(super) fn observe<'input, 'locale>(
        &mut self,
        record: &Record<'f>,
        form: RecordForm,
        original: StreamEvidence<'input, '_, 'locale>,
        bytes: &mut Vec<u8>,
    ) -> Result<(RecordStreamRows<'input, 'locale>, usize), RecordExportError> {
        let tree = self.trees.build_positioned_partial(record)?;
        let row = self
            .lines
            .write_observed(original, &tree, bytes)
            .map_err(|error| write_error(form, error))?;
        Ok((row, tree.tree().error_count()))
    }

    pub(super) fn write_part<'r>(
        &mut self,
        lines: &[Line<'r, 'f>],
        options: &RecordExportOptions<'_>,
        form: RecordForm,
        retain_receipt: bool,
    ) -> Part<'r, 'f> {
        let mut part = Part::new(retain_receipt);
        for line in lines {
            let start = part.bytes.len();
            let result = self
                .trees
                .build(line.record)
                .map_err(RecordExportError::from)
                .and_then(|tree| {
                    self.lines
                        .write(&tree, options.annotations(), &mut part.bytes)
                        .map_err(|error| write_error(form, error))?;
                    Ok(tree.error_count())
                });
            match result {
                Ok(errors) => part.written(line.record, errors, start),
                Err(error) => part.failed(line.record, error, start),
            }
            if let Some(progress) = options.progress {
                progress();
            }
        }
        part
    }
}

fn write_error(form: RecordForm, source: std::io::Error) -> ExtractionError {
    ExtractionError::Write {
        path: PathBuf::from(form.file().unwrap_or(NDJSON_FILE)),
        source,
    }
}
