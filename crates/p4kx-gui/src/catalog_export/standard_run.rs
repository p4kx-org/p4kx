// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The P4KX catalog run.

use std::time::SystemTime;

use p4kx_export::{
    CatalogError, CatalogOptions, CatalogProgress, Compression, StarmapTraversalBudget,
    write_catalog_file_from,
};
use p4kx_extraction::ProvenanceMode;

use super::job::Outcome;
use super::refusal::Refusal;
use super::run::Run;
use super::{CatalogExportOptions, CatalogExportSummary};
use crate::model::describe;

impl Run {
    /// Writes the P4KX catalog with `options` and `provenance_mode`.
    pub(super) fn standard(
        &self,
        options: &CatalogExportOptions,
        provenance_mode: ProvenanceMode,
    ) -> Outcome {
        let source = match self.read() {
            Ok(source) => source,
            Err(outcome) => return outcome,
        };
        let progress = |progress: CatalogProgress| self.shared.report(progress);
        let patches = crate::public_patches::current();
        let catalog_options = CatalogOptions {
            filter: options.filter.as_ref(),
            exported_at: SystemTime::now(),
            cancel: Some(&self.cancel),
            progress: Some(&progress),
            public_patches: Some(&patches),
            starmap_budget: StarmapTraversalBudget::default(),
            publication_mode: options.publication_mode,
        };
        let created = write_catalog_file_from(
            source.archive,
            &source.forge.entry,
            catalog_options.with_provenance_mode(provenance_mode),
            Compression::for_path(&self.file),
            || self.create(&source.protection),
        );
        let (summary, file) = match created {
            Ok(created) => created,
            Err(CatalogError::Cancelled) => return Outcome::Cancelled,
            Err(error) if crate::installation::guard_cancelled(&error) => {
                return Outcome::Cancelled;
            }
            Err(CatalogError::IncompleteExport(report)) => {
                return Outcome::Incomplete(Refusal::new(report));
            }
            Err(error) => return Outcome::Failed(describe(&error)),
        };
        if let Err(outcome) = self.commit(file) {
            return outcome;
        }
        Outcome::Written(Box::new(CatalogExportSummary {
            file: self.file.clone(),
            summary,
        }))
    }
}
