// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::hash::Hash;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::{Archive, ProvenanceMode, SourceInventory};
use serde::Serialize;
use serde_json::Value;

use super::compare_rows::{ComparedRows, Projection, RowSelection};
use super::measurement;
use super::retained_origins::RetainedOriginClosure;
use super::selected_origins::SelectedOrigins;
use super::{BoundMeasurement, Counts, Origins, ScopedTextProof, Table, TestResult};
use super::{SOURCES, USES};
use crate::catalog_capture::CatalogCapture;
use crate::real_archive_catalog_size::artifact;
use crate::real_archive_mining_sdk_parity::MiningProof;

pub(crate) fn verify_tables<const TABLES: usize>(
    paths: [&str; TABLES],
    read_sdk: impl FnOnce(&Archive, &mut Origins) -> TestResult<[Table; TABLES]>,
) -> TestResult<Counts<TABLES>> {
    super::with_bound_measurement(|archive, measurement| {
        let mut origins = Origins::default();
        let tables = read_sdk(archive, &mut origins)?;
        if tables
            .iter()
            .any(|table| table.provenance_mode == ProvenanceMode::MarkersOnly)
        {
            measurement.verify_tables_with_retained_origins(paths, &tables, origins)
        } else {
            measurement.verify_tables(paths, &tables, &origins)
        }
    })
}

impl BoundMeasurement {
    pub(crate) fn verify_tables_with_retained_marker_origins<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
    ) -> TestResult<Counts<TABLES>> {
        self.verify_table_scope_with_retained_marker_origins(paths, tables, &[], None)
    }

    pub(crate) fn verify_table_scope_with_retained_marker_origins<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        arrays: &[(&str, &[Value])],
        texts: Option<&ScopedTextProof>,
    ) -> TestResult<Counts<TABLES>> {
        if tables
            .iter()
            .any(|table| table.provenance_mode != ProvenanceMode::MarkersOnly)
        {
            return Err("a retained marker table has the wrong provenance profile".into());
        }
        self.verify_scope(
            paths,
            tables,
            arrays,
            ProvenanceMode::MarkersOnly,
            &Origins::default(),
            &SupplementalScope::RetainedMarker {
                origins: &RetainedOriginClosure::default(),
                texts,
            },
        )
    }

    pub(crate) fn verify_tables<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        origins: &Origins,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_tables_and_arrays(paths, tables, &[], origins)
    }

    pub(crate) fn verify_tables_with_retained_origins<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        independent_origins: Origins,
    ) -> TestResult<Counts<TABLES>> {
        let retained = RetainedOriginClosure::with_expected(independent_origins);
        self.verify_scope(
            paths,
            tables,
            &[],
            ProvenanceMode::MarkersOnly,
            &Origins::default(),
            &SupplementalScope::RetainedMarker {
                origins: &retained,
                texts: None,
            },
        )
    }

    pub(crate) fn verify_tables_and_arrays<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        arrays: &[(&str, &[Value])],
        origins: &Origins,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_table_scope(paths, tables, arrays, origins, None)
    }

    /// Compares the selected tables and marker-only bare arrays in one Full-file pass.
    pub(crate) fn verify_tables_and_marker_arrays<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        arrays: &[(&str, &[Value])],
        origins: &Origins,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_scope(
            paths,
            tables,
            arrays,
            ProvenanceMode::MarkersOnly,
            origins,
            &SupplementalScope::Texts(None),
        )
    }

    pub(crate) fn verify_table_scope<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        arrays: &[(&str, &[Value])],
        origins: &Origins,
        texts: Option<&ScopedTextProof>,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_scope(
            paths,
            tables,
            arrays,
            ProvenanceMode::Full,
            origins,
            &SupplementalScope::Texts(texts),
        )
    }

    pub(crate) fn verify_mining_marker_scope<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        exact_arrays: &[(&str, &[Value])],
        independently_exported: Origins,
        mining: &MiningProof<'_>,
    ) -> TestResult<Counts<TABLES>> {
        if tables
            .iter()
            .any(|table| table.provenance_mode != ProvenanceMode::MarkersOnly)
        {
            return Err("a mining companion table must use SDK markers".into());
        }
        let retained = RetainedOriginClosure::with_expected(independently_exported);
        self.verify_scope(
            paths,
            tables,
            exact_arrays,
            ProvenanceMode::Full,
            &Origins::default(),
            &SupplementalScope::Mining {
                mining,
                origins: &retained,
            },
        )
    }

    fn verify_scope<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        arrays: &[(&str, &[Value])],
        array_mode: ProvenanceMode,
        origins: &Origins,
        scope: &SupplementalScope<'_>,
    ) -> TestResult<Counts<TABLES>> {
        self.watch.check()?;
        let mut capture = measurement::normal_capture();
        scope.project(&mut capture, origins);
        project_rows(
            &mut capture,
            paths,
            tables,
            arrays,
            array_mode,
            scope.retained_marker(),
        );
        let catalog = artifact::read_completed(&self.directory, |input| Ok(capture.read(input)?))?;
        self.binding.check_catalog(&catalog)?;
        for (path, table) in paths.into_iter().zip(tables) {
            super::check_table(&catalog, path, table)?;
        }
        for &(path, rows) in arrays {
            super::check_row_array_count(&catalog, path, rows.len())?;
        }
        let (source_uses, physical_sources) = if let Some(retained) = scope.retained_marker() {
            self.verify_retained_origin_counts(retained, &catalog)?
        } else {
            origins.verify(&catalog)?;
            origins.contributing_counts()
        };
        scope.verify(&catalog)?;
        self.watch.check()?;
        Ok(Counts {
            rows: tables.each_ref().map(|table| table.rows.len()),
            source_uses,
            physical_sources,
        })
    }
}

fn project_rows<'scope, const TABLES: usize>(
    capture: &mut CatalogCapture<Projection<'scope>>,
    paths: [&'scope str; TABLES],
    tables: &'scope [Table; TABLES],
    arrays: &[(&'scope str, &'scope [Value])],
    array_mode: ProvenanceMode,
    origins: Option<&'scope RetainedOriginClosure>,
) {
    for (path, table) in paths.into_iter().zip(tables) {
        capture.keep(&format!("{path}/availability"));
        capture.project(
            &format!("{path}/rows"),
            Projection::Rows(table.compared_rows(path).with_retained_origins(
                origins.filter(|_| table.provenance_mode == ProvenanceMode::MarkersOnly),
            )),
        );
    }
    for &(path, rows) in arrays {
        capture.project(
            path,
            Projection::Rows(
                ComparedRows::bare_array(path, rows, RowSelection::All)
                    .with_provenance_mode(array_mode)
                    .with_retained_origins(
                        origins.filter(|_| array_mode == ProvenanceMode::MarkersOnly),
                    ),
            ),
        );
    }
}

enum SupplementalScope<'scope> {
    Texts(Option<&'scope ScopedTextProof>),
    Mining {
        mining: &'scope MiningProof<'scope>,
        origins: &'scope RetainedOriginClosure,
    },
    RetainedMarker {
        origins: &'scope RetainedOriginClosure,
        texts: Option<&'scope ScopedTextProof>,
    },
}

impl SupplementalScope<'_> {
    fn project<'scope>(
        &'scope self,
        capture: &mut CatalogCapture<Projection<'scope>>,
        origins: &'scope Origins,
    ) {
        if let Some(retained) = self.retained_marker() {
            retained.project(capture);
        } else {
            capture.project(USES, Projection::Origins(SelectedOrigins(&origins.uses)));
            capture.project(
                SOURCES,
                Projection::Origins(SelectedOrigins(&origins.sources)),
            );
        }
        match self {
            Self::Texts(texts) => {
                if let Some(texts) = texts {
                    texts.project(capture);
                }
            }
            Self::Mining { mining, origins } => mining.project_retained(capture, origins),
            Self::RetainedMarker { origins, texts } => {
                if let Some(texts) = texts {
                    texts.project_retained_markers(capture, origins);
                }
            }
        }
    }

    const fn retained_marker(&self) -> Option<&RetainedOriginClosure> {
        match self {
            Self::RetainedMarker { origins, .. } | Self::Mining { origins, .. } => Some(origins),
            Self::Texts(_) => None,
        }
    }

    fn verify(&self, catalog: &Value) -> TestResult {
        match self {
            Self::Texts(texts) | Self::RetainedMarker { texts, .. } => {
                if let Some(texts) = texts {
                    texts.verify(catalog)?;
                }
                Ok(())
            }
            Self::Mining { mining, .. } => {
                mining.verify(catalog)?;
                mining.report(catalog)
            }
        }
    }
}

impl Table {
    pub(crate) fn complete_marker_rows(
        availability: DatasetAvailability,
        rows: Vec<Value>,
    ) -> TestResult<Self> {
        Self::from_wire(
            availability,
            rows,
            RowSelection::All,
            ProvenanceMode::MarkersOnly,
        )
    }

    pub(crate) fn selected_starmap_placement_markers(
        indices: [u32; 2],
        rows: Vec<Value>,
    ) -> TestResult<Self> {
        Ok(Self::from_wire(
            DatasetAvailability::Available,
            rows,
            RowSelection::StarmapPlacementRecords(indices),
            ProvenanceMode::MarkersOnly,
        )?
        .require_nonlocalized_origins())
    }
}

pub(crate) fn capture_marker_rows<Row: Serialize, Id: Eq + Hash>(
    availability: DatasetAvailability,
    rows: &[Row],
    inventory: &SourceInventory,
    identity: impl Fn(&Value) -> TestResult<Id>,
) -> TestResult<Table> {
    super::require_marker_inventory(inventory)?;
    super::capture_rows(
        availability,
        rows,
        inventory,
        &mut Origins::default(),
        identity,
    )
}

#[cfg(test)]
#[path = "real_archive_catalog_scope_parity_tests.rs"]
mod tests;
