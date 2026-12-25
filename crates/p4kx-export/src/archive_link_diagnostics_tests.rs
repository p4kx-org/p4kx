// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, ProvenanceMode};
use p4kx_testkit::TestEntry;

use super::{MEDIA, OWNER, SOIL, TARGET, TestResult};
use crate::catalog_queries::terrain;
use crate::catalog_read::loose_archive_path::Resolver;
use crate::catalog_read::loose_definition::DefinitionIssue;
use crate::catalog_read::original::{self, EntryCapture};
use crate::catalog_v3::catalog_definitions::{ecosystem, geology_set, soil};
use crate::export_ledger::ExportLedger;
use crate::{CatalogError, CatalogOptions, ExportDiagnosticCode, Kind};

#[test]
fn missing_links_retain_row_issues_and_only_checked_ledger_diagnostics() -> TestResult {
    let geology = format!(r#"{{"GUID":"{OWNER}","scatteredAssets":["{TARGET}"]}}"#);
    let ecosystem =
        format!(r#"{{"GUID":"{OWNER}","Textures":{{"ecoSystemClimateTexture":"{MEDIA}"}}}}"#);
    let (_folder, archive) = super::open([
        TestEntry::stored(SOIL, super::soil()),
        TestEntry::stored("Data/Libs/Planets/geology_sets/fixture.geology", geology),
        TestEntry::stored("Data/Libs/EcoSystems/fixture.eco", ecosystem),
    ])?;
    let values =
        original::with_entry_values(&archive, |capture| project_missing_links(&archive, capture))?;
    assert!(values.field_diagnostics.is_empty(), "row issues only");
    let checked =
        original::with_entry_capture_mode(&archive, ProvenanceMode::MarkersOnly, |capture| {
            project_missing_links(&archive, capture)
        })?;
    let kinds = checked
        .field_diagnostics
        .iter()
        .map(|issue| issue.kind)
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [
            Some(Kind::Soils),
            Some(Kind::GeologySets),
            Some(Kind::Ecosystems)
        ],
        "each checked link records its diagnostic"
    );
    Ok(())
}

fn project_missing_links(
    archive: &Archive,
    capture: &EntryCapture<'_>,
) -> Result<ExportLedger, CatalogError> {
    let options = CatalogOptions::new(UNIX_EPOCH);
    let mut ledger = ExportLedger::default();
    let mut soils = soil::read(archive, capture, &mut ledger, &options)?;
    let mut geology = geology_set::read(archive, capture, &mut ledger, &options)?;
    let guids = soils
        .rows
        .iter()
        .flat_map(soil::Soil::required_guids)
        .chain(
            geology
                .rows
                .iter()
                .flat_map(geology_set::GeologySet::required_guids),
        );
    let index = terrain::target_index(archive, capture, None, guids)?;
    for row in &mut soils.rows {
        row.link(&index, capture, &mut ledger)?;
        check_issue(&row.issues, "soilTextureSetGUID");
    }
    for row in &mut geology.rows {
        row.link(&index, capture, &mut ledger, None)?;
        check_issue(&row.issues, "scatteredAssets[]");
    }
    let mut paths = Resolver::new(archive, capture, None);
    let ecosystems = ecosystem::read(archive, capture, &mut ledger, &options, &mut paths)?;
    for row in &ecosystems.rows {
        check_issue(&row.issues, "Textures.ecoSystemClimateTexture");
    }
    assert_eq!(
        (soils.rows.len(), geology.rows.len(), ecosystems.rows.len()),
        (1, 1, 1),
        "all readable owners survive missing links"
    );
    Ok(ledger)
}

fn check_issue(issues: &[DefinitionIssue], field: &str) {
    assert!(
        matches!(issues, [issue] if issue.field() == field && issue.code() == ExportDiagnosticCode::DanglingReference),
        "one missing link for {field}"
    );
}
