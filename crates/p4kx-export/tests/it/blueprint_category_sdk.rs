// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordSelection, read_blueprint_categories,
};
use p4kx_export::{Filter, build_catalog_from};
use p4kx_extraction::DataForgeEntry;
use serde_json::Value;

use crate::blueprint_category_v3_fixture as fixture;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;

const OUTSIDE: &str = "libs/foundry/records/crafting/blueprintcategories/outside/other.xml";
const LEFTOVER: &str = "BlueprintCategoryRecord.Test_Leftover";

#[test]
fn category_query_matches_the_same_filtered_catalog_row() -> TestResult {
    let data = fixture::single().record(fixture::category(fixture::LOWER, "Ordinary", OUTSIDE));
    let (_folder, archive) = common::open(&data, DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let filter = Filter::new("*/included/*");
    let mut options = common::options();
    options.filter = Some(&filter);
    let catalog: Value = serde_json::from_slice(
        build_catalog_from(&archive, &entry, options.with_full_provenance())?.json(),
    )?;
    let filtered = fixture::rows(&catalog)?;
    let [original] = filtered else {
        return Err("the path filter excludes the other category".into());
    };

    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let selected =
        session.read_blueprint_categories(CatalogRecordSelection::RecordIndex(0), None)?;
    let row = selected.rows.first().ok_or("selected physical category")?;
    assert_eq!(selected.rows.len(), 1, "one exact physical owner");
    let mut markers = original.clone();
    project_full_value(&mut markers)?;
    assert_eq!(
        serde_json::to_value(row)?,
        markers,
        "same row values and marker"
    );
    assert_marker_inventory(&selected.source_inventory);
    let origin = row.source.guid.origin();
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "authored DCB is encrypted"
    );
    let uses = proof::uses(&catalog, proof::at(original, "/guid")?)?;
    assert!(
        !uses.is_empty(),
        "the original category GUID carries evidence"
    );
    for used in uses {
        let source = proof::source(&catalog, used)?;
        assert_eq!(
            proof::at(source, "/path/value")?,
            "Data\\Game2.dcb",
            "the selected DataForge supplies the original category GUID"
        );
    }
    proof::closure(&catalog)
}

#[test]
fn category_queries_keep_duplicate_guids_and_exclude_leftover_records() -> TestResult {
    let data = fixture::single()
        .record(fixture::category(fixture::CATEGORY, "Duplicate", OUTSIDE))
        .record(fixture::category(fixture::LEFTOVER, LEFTOVER, OUTSIDE));
    let (_folder, archive) = common::open(&data, DcbOrigin::Plain)?;
    let all = read_blueprint_categories(&archive, CatalogRecordSelection::All, None)?;
    assert_eq!(
        all.coverage.skipped_leftovers, 1,
        "canonical leftover policy"
    );
    let source_guid = *all
        .rows
        .first()
        .and_then(|row| row.source.guid.value())
        .ok_or("original GUID")?;
    let selected =
        read_blueprint_categories(&archive, CatalogRecordSelection::Guid(source_guid), None)?;
    let indices: Vec<_> = selected
        .rows
        .iter()
        .filter_map(|row| row.source.record_index.value().copied())
        .collect();
    assert_eq!(
        indices,
        [0, 1],
        "a GUID selects all admitted physical owners in definition order"
    );
    let excluded =
        read_blueprint_categories(&archive, CatalogRecordSelection::RecordIndex(2), None)?;
    assert!(excluded.rows.is_empty());
    assert_eq!(excluded.coverage.skipped_leftovers, 1);
    Ok(())
}
