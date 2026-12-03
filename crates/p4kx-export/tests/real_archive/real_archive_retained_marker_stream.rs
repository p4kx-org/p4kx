// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use serde_json::Value;

use super::super::retained_origins::{
    RetainedOriginClosure, RetainedOriginProjection, verify_members,
};
use super::wire::RowDigest;
use super::{
    BoundMeasurement, Counts, Projection, ScopedTextProof, StreamedRowPaths, TestResult,
    measurement,
};
use crate::catalog_capture::CatalogCapture;

#[derive(Clone, Copy)]
pub(super) struct RetainedMarkerEvidence<'scope, const TABLES: usize> {
    pub(super) rows: [RowDigest; TABLES],
    pub(super) members: &'scope [(&'scope str, &'scope Value)],
    pub(super) texts: Option<&'scope ScopedTextProof>,
}

impl BoundMeasurement {
    pub(super) fn verify_retained_marker_scope<const TABLES: usize>(
        &self,
        paths: StreamedRowPaths<'_, TABLES>,
        availability: [DatasetAvailability; TABLES],
        evidence: RetainedMarkerEvidence<'_, TABLES>,
        extend_capture: impl for<'scope> FnOnce(&mut CatalogCapture<Projection<'scope>>),
        verify_extra: impl FnOnce(&Value) -> TestResult,
    ) -> TestResult<Counts<TABLES>> {
        self.watch.check()?;
        let RetainedMarkerEvidence {
            rows,
            members,
            texts,
        } = evidence;
        if rows.iter().any(RowDigest::has_full_rows) {
            return Err("retained marker verification requires SDK marker rows".into());
        }
        let origins = RetainedOriginClosure::default();
        let mut capture = measurement::normal_capture();
        paths.project(&mut capture, &availability, &rows, |row| {
            Projection::RetainedOrigins(RetainedOriginProjection::Rows(row, &origins))
        })?;
        for &(path, _) in members {
            origins.project_member(&mut capture, path);
        }
        if let Some(texts) = texts {
            texts.project_retained_markers(&mut capture, &origins);
        }
        origins.project(&mut capture);
        extend_capture(&mut capture);
        let catalog = self.read_catalog(&capture)?;
        verify_extra(&catalog)?;
        paths.verify(&catalog, &availability, &rows)?;
        verify_members(&catalog, members)?;
        if let Some(texts) = texts {
            texts.verify(&catalog)?;
        }
        let (source_uses, physical_sources) = origins.counts(&catalog)?;
        self.watch.check()?;
        Ok(Counts {
            rows: rows.map(|row| row.count),
            source_uses,
            physical_sources,
        })
    }
}
