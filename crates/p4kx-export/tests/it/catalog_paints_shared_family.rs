// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::equipment::paints::{Paint, PaintSelection};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::Archive;
use serde_json::Value;

use super::{EXPORTED_AT, TestResult, UNIX_EPOCH, guid};
use crate::paints_fixture::family::{self, FINISHES, FIRST, MODELS};

fn pair(paint: &Paint) -> (String, Vec<String>) {
    (
        paint.item_guid().to_string(),
        paint.ship_guids().map(|id| id.to_string()).collect(),
    )
}

#[test]
fn hm6_family_tags_widen_compatibility_even_with_a_renamed_selector_and_empty_flags() -> TestResult
{
    for shared in [false, true] {
        let dir = tempfile::tempdir()?;
        let archive = Archive::open_with_key(
            family::write(dir.path(), shared)?,
            Some(p4kx_testkit::test_key()),
        )?;
        let expected = FINISHES
            .into_iter()
            .enumerate()
            .map(|(index, model)| {
                let ships = if shared {
                    MODELS.map(guid).to_vec()
                } else {
                    vec![guid(MODELS[model])]
                };
                (guid(FIRST + index as u128), ships)
            })
            .collect::<BTreeMap<_, _>>();

        let mut options = CatalogOptions::new(UNIX_EPOCH + EXPORTED_AT);
        options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
        let built = build_catalog(&archive, options.with_full_provenance())?;
        let catalog: Value = serde_json::from_slice(built.json())?;
        let paints = catalog["paints"].as_array().ok_or("paints")?;
        assert_eq!(paints.len(), expected.len());
        for ((id, ships), row) in expected.iter().zip(paints) {
            assert_eq!(row["itemGuid"], *id);
            assert_eq!(row["shipGuids"], serde_json::to_value(ships)?);
        }

        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let mut visited = Vec::new();
        let summary = parsed.visit_paint_compatibility(
            CatalogRecordSelection::All,
            None,
            |row| -> TestResult {
                visited.push((row.record_index(), pair(row.paint())));
                Ok(())
            },
        )?;
        assert_eq!(summary.row_count, expected.len());
        assert_eq!(visited.len(), expected.len());
        for ((index, visited_pair), expected_pair) in visited.into_iter().zip(expected) {
            assert_eq!(visited_pair, expected_pair);
            let exact =
                parsed.read_paint_compatibility(PaintSelection::RecordIndex(index), None)?;
            assert_eq!(pair(&exact.row.ok_or("exact paint")?), expected_pair);
        }
    }
    Ok(())
}
