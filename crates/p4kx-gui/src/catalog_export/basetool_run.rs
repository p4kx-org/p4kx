// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The reduced Basetool catalog run, the producer of `p4kx catalog basetool`.

use std::path::Path;
use std::time::SystemTime;

use p4kx_export::{BasetoolCatalogOptions, write_basetool_catalog_file_from};

use super::BasetoolExportSummary;
use super::job::Outcome;
use super::run::Run;
use crate::model::describe;

impl Run {
    /// Writes the reduced Basetool catalog; its staged rows are spooled next to the chosen file.
    pub(super) fn basetool(&self) -> Outcome {
        let source = match self.read() {
            Ok(source) => source,
            Err(outcome) => return outcome,
        };
        let scratch = self
            .file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if let Err(error) = source
            .protection
            .ensure_writable(scratch, self.cancel.flag())
        {
            return if error.is_cancelled() {
                Outcome::Cancelled
            } else {
                Outcome::Failed(describe(&error))
            };
        }
        let patches = crate::public_patches::current();
        let mut options = BasetoolCatalogOptions::new(SystemTime::now());
        options.cancel = Some(&self.cancel);
        options.public_patches = Some(&patches);
        let created = write_basetool_catalog_file_from(
            source.archive,
            &source.forge.entry,
            &options,
            scratch,
            || self.create(&source.protection),
        );
        let (summary, file) = match created {
            Ok(created) => created,
            Err(error) if error.is_cancelled() || crate::installation::guard_cancelled(&error) => {
                return Outcome::Cancelled;
            }
            Err(error) if error.is_refusal() => return Outcome::Refused(describe(&error)),
            Err(error) => return Outcome::Failed(describe(&error)),
        };
        if let Err(outcome) = self.commit(file) {
            return outcome;
        }
        Outcome::WrittenBasetool(BasetoolExportSummary {
            file: self.file.clone(),
            summary,
        })
    }
}
