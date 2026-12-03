// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::ProvenanceMode;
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

impl BoundMeasurement {
    pub(crate) fn verify_tables_with_retained_marker_origins<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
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
            &[],
            ProvenanceMode::MarkersOnly,
            &Origins::default(),
            &SupplementalScope::RetainedMarker(&RetainedOriginClosure::default()),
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

    pub(crate) fn verify_tables_arrays_and_mining<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        tables: &[Table; TABLES],
        arrays: &[(&str, &[Value])],
        origins: &Origins,
        mining: &MiningProof<'_>,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_scope(
            paths,
            tables,
            arrays,
            ProvenanceMode::Full,
            origins,
            &SupplementalScope::Mining(mining),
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
        for (path, table) in paths.iter().zip(tables) {
            capture.keep(&format!("{path}/availability"));
            capture.project(
                &format!("{path}/rows"),
                Projection::Rows(
                    table
                        .compared_rows(path)
                        .with_retained_origins(scope.retained_marker()),
                ),
            );
        }
        for &(path, rows) in arrays {
            capture.project(
                path,
                Projection::Rows(
                    ComparedRows::bare_array(path, rows, RowSelection::All)
                        .with_provenance_mode(array_mode),
                ),
            );
        }
        let catalog = artifact::read_completed(&self.directory, |input| Ok(capture.read(input)?))?;
        self.binding.check_catalog(&catalog)?;
        for (path, table) in paths.into_iter().zip(tables) {
            super::check_table(&catalog, path, table)?;
        }
        for &(path, rows) in arrays {
            super::check_row_array_count(&catalog, path, rows.len())?;
        }
        let (source_uses, physical_sources) = scope.counts(&catalog, origins)?;
        scope.verify(&catalog)?;
        self.watch.check()?;
        Ok(Counts {
            rows: tables.each_ref().map(|table| table.rows.len()),
            source_uses,
            physical_sources,
        })
    }
}

enum SupplementalScope<'scope> {
    Texts(Option<&'scope ScopedTextProof>),
    Mining(&'scope MiningProof<'scope>),
    RetainedMarker(&'scope RetainedOriginClosure),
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
            Self::Mining(mining) => mining.project(capture),
            Self::RetainedMarker(_) => {}
        }
    }

    const fn retained_marker(&self) -> Option<&RetainedOriginClosure> {
        match self {
            Self::RetainedMarker(origins) => Some(origins),
            _ => None,
        }
    }

    fn counts(&self, catalog: &Value, origins: &Origins) -> TestResult<(usize, usize)> {
        if let Some(retained) = self.retained_marker() {
            retained.counts(catalog)
        } else {
            origins.verify(catalog)?;
            Ok(origins.contributing_counts())
        }
    }

    fn verify(&self, catalog: &Value) -> TestResult {
        match self {
            Self::Texts(Some(texts)) => texts.verify(catalog),
            Self::Texts(None) | Self::RetainedMarker(_) => Ok(()),
            Self::Mining(mining) => {
                mining.verify(catalog)?;
                mining.report(catalog)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::super::compare_rows::{ComparedRows, Projection, RowSelection};
    use super::super::selected_origins::SelectedOrigins;
    use super::super::{Origins, SOURCES, TestResult, USES};
    use crate::catalog_capture::CatalogCapture;
    use crate::real_archive_mining_sdk_parity::MiningRows;

    const TURRET: &str = "/configurations/turretHealth";
    const PROFILES: &str = "/configurations/clientProfileSettings/documents";

    struct CaptureFixture {
        input: Value,
        turret: Vec<Value>,
        documents: Vec<Value>,
        names: BTreeSet<&'static str>,
        origins: Origins,
    }

    impl CaptureFixture {
        fn new() -> Self {
            let turret = vec![json!({"owner": 1}), json!({"owner": 2})];
            let documents = vec![
                json!({"kind": "general"}),
                json!({"kind": "virtualReality"}),
            ];
            let used = json!({"id": "u", "source": "s"});
            let source = json!({"id": "s", "path": "fixture"});
            Self {
                input: json!({
                    "texts": {"publicNames": [{"id": {"value": "skip"}}, {"id": {"value": "keep"}}]},
                    "configurations": {
                        "turretHealth": {"rows": turret},
                        "clientProfileSettings": {"documents": documents}
                    },
                    "provenance": {"uses": [used], "sources": [source]}
                }),
                turret,
                documents,
                names: BTreeSet::from(["keep"]),
                origins: Origins {
                    uses: std::iter::once(("u".to_owned(), used)).collect(),
                    sources: std::iter::once(("s".to_owned(), source)).collect(),
                },
            }
        }

        fn capture(&self) -> CatalogCapture<Projection<'_>> {
            let mut capture = CatalogCapture::default();
            capture.project(
                "/texts/publicNames",
                Projection::MiningRows(MiningRows::Texts(&self.names)),
            );
            capture.project(
                &format!("{TURRET}/rows"),
                Projection::Rows(ComparedRows::table(TURRET, &self.turret, RowSelection::All)),
            );
            capture.project(
                PROFILES,
                Projection::Rows(ComparedRows::bare_array(
                    PROFILES,
                    &self.documents,
                    RowSelection::All,
                )),
            );
            capture.project(
                USES,
                Projection::Origins(SelectedOrigins(&self.origins.uses)),
            );
            capture.project(
                SOURCES,
                Projection::Origins(SelectedOrigins(&self.origins.sources)),
            );
            capture
        }
    }

    #[test]
    fn shared_capture_preserves_selected_mining_rows_and_ordered_supplemental_rows() -> TestResult {
        let fixture = CaptureFixture::new();
        let capture = fixture.capture();
        let bytes = serde_json::to_vec(&fixture.input)?;
        let selected = capture.read(bytes.as_slice())?;
        assert_eq!(
            selected.pointer("/texts/publicNames"),
            Some(&json!([{"id": {"value": "keep"}}])),
            "Mining keeps the selected text identity"
        );
        assert_eq!(
            selected.pointer(&format!("{TURRET}/rows")),
            Some(&json!(2)),
            "all turret rows compared"
        );
        assert_eq!(
            selected.pointer(PROFILES),
            Some(&json!(2)),
            "both profile roles compared"
        );
        fixture.origins.verify(&selected)?;
        for path in [format!("{TURRET}/rows"), PROFILES.to_owned()] {
            let mut changed = fixture.input.clone();
            changed
                .pointer_mut(&path)
                .and_then(Value::as_array_mut)
                .ok_or("fixture rows")?
                .reverse();
            assert!(
                capture
                    .read(serde_json::to_vec(&changed)?.as_slice())
                    .is_err(),
                "row order must remain exact at {path}"
            );
        }
        Ok(())
    }

    #[test]
    fn shared_capture_rejects_changed_origin_and_trailing_or_truncated_json() -> TestResult {
        let fixture = CaptureFixture::new();
        let capture = fixture.capture();
        let mut changed = fixture.input.clone();
        changed["provenance"]["sources"][0]["path"] = json!("wrong");
        let selected = capture.read(serde_json::to_vec(&changed)?.as_slice())?;
        assert!(
            fixture.origins.verify(&selected).is_err(),
            "contributing source values remain exact"
        );
        let mut bytes = serde_json::to_vec(&fixture.input)?;
        bytes.extend_from_slice(b"{}");
        assert!(
            capture.read(bytes.as_slice()).is_err(),
            "a second JSON document is rejected"
        );
        bytes.truncate(bytes.len() - 3);
        assert!(
            capture.read(bytes.as_slice()).is_err(),
            "a truncated document is rejected"
        );
        Ok(())
    }
}
