// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::sync::Mutex;

use p4kx_extraction::{DataForge, RecordTree, SourceEvidenceError};

use super::{Capture, ExportLedger, RecordObservation};
use crate::CatalogError;
use crate::export_diagnostic::ExportSourceRole;
use crate::export_evidence_lock::lock;

/// Physical records whose full field walk completed within one marker query.
pub(crate) struct CompleteInspections<'source> {
    forge: &'source DataForge<'source>,
    records: Mutex<HashSet<u32>>,
}

impl<'source> CompleteInspections<'source> {
    pub(crate) fn new(forge: &'source DataForge<'source>) -> Self {
        Self {
            forge,
            records: Mutex::new(HashSet::new()),
        }
    }
}

impl<'f> Capture<'f> {
    pub(crate) const fn with_complete_inspections(
        mut self,
        inspections: Option<&'f CompleteInspections<'f>>,
    ) -> Self {
        self.complete_inspections = inspections;
        self
    }

    pub(super) fn inspect_dependency<'source>(
        &self,
        tree: &RecordTree<'source>,
        admission: &RecordObservation<'_, 'source>,
    ) -> Result<ExportLedger, CatalogError> {
        let record = admission.record();
        if let Some(cache) = self.complete_inspections {
            if !record.is_from(cache.forge) {
                return Err(SourceEvidenceError::ForeignEvidence.into());
            }
            if lock(&cache.records)?.contains(&record.index()) {
                admission.check_tree(tree)?;
                crate::catalog_query_session::checkpoint(self.cancel.as_ref())?;
                // SDK coverage folds only incomplete inspections. Each caller still observes
                // its own source operations, selection, path proofs and diagnostics.
                return Ok(ExportLedger::default());
            }
        }
        let ledger = crate::export_field_walk::inspect_observed(
            self.input,
            tree,
            admission,
            Some(self.kind),
            ExportSourceRole::Dependency,
            self.cancel.as_ref(),
        )?;
        if let Some(cache) = self.complete_inspections
            && let [inspection] = ledger.field_inspections.as_slice()
            && inspection.complete
        {
            lock(&cache.records)?.insert(record.index());
        }
        Ok(ledger)
    }
}
