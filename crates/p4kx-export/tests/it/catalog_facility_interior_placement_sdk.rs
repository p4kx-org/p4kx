// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::equipment::FacilityInteriorPlacementSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_extraction::{DataForgeEntry, SourceValueState};
use serde_json::{Value, json};

use super::scoped_coverage::coverage_markers;
use super::{TestResult, common, fixture, interior_rows, proof};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[test]
fn sdk_interior_placements_match_the_canonical_ship_rows_and_sources() -> TestResult {
    for (case, count, attached) in [
        (fixture::Case::Direct, 2, false),
        (fixture::Case::ItemRooms, 4, true),
        (fixture::Case::HelperFrame, 2, false),
        (fixture::Case::AmbiguousClass, 0, false),
    ] {
        let (_folder, archive) = fixture::archive(case)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalog = FixtureCatalogs::build(&archive, &entry, common::options())?;
        let session = CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        let sdk = parsed.read_facility_interior_placements(0, None)?;
        assert!(
            matches!(sdk.availability, DatasetAvailability::Available),
            "the fixture declares original facility sources"
        );
        assert_eq!(
            sdk.coverage.root_state,
            SourceValueState::Present,
            "the selected physical Ship owns these rooms"
        );
        assert_eq!(
            sdk.rows.len(),
            count,
            "the direct, attached and conflicting fixtures preserve their distinct occurrences"
        );
        for row in &sdk.rows {
            let placement = row.interior_placement().ok_or("typed Interior placement")?;
            assert!(
                placement.position().value().is_some(),
                "each placement has a physical SOC Entity position"
            );
            assert_eq!(
                placement.loadout_position().is_some(),
                attached,
                "only the attached rooms carry their exact Loadout path"
            );
        }
        verify_wire_and_evidence(&sdk, &catalog, case)?;
        let foreign_root = parsed.read_facility_interior_placements(u32::MAX, None)?;
        assert_marker_inventory(&foreign_root.coverage.source_inventory);
        assert!(
            foreign_root.coverage.root_state != SourceValueState::Present
                && foreign_root.rows.is_empty()
                && foreign_root.coverage.rows.is_empty(),
            "an invalid physical selector cannot widen to another Ship"
        );
    }
    Ok(())
}

fn verify_wire_and_evidence(
    sdk: &FacilityInteriorPlacementSnapshot,
    catalog: &FixtureCatalogs,
    case: fixture::Case,
) -> TestResult {
    assert_marker_inventory(&sdk.coverage.source_inventory);
    assert_eq!(
        serde_json::to_value(&sdk.rows)?,
        serde_json::to_value(placement_markers(catalog)?)?,
        "selected placement order, transforms and configuration joins keep their markers"
    );
    assert_eq!(
        serde_json::to_value(&sdk.coverage.rows)?,
        *coverage_markers(catalog)?,
        "selected coverage keeps the original values and markers"
    );
    if matches!(case, fixture::Case::HelperFrame) {
        verify_original_model(&catalog.full)?;
    }
    if matches!(case, fixture::Case::AmbiguousClass) {
        assert!(
            !sdk.coverage.complete,
            "the ambiguous physical class remains visible as incomplete coverage"
        );
    }
    Ok(())
}

pub(super) fn placement_markers(catalog: &FixtureCatalogs) -> TestResult<Vec<&Value>> {
    let path = "/placements/facilityInstances/rows";
    for (index, row) in proof::rows(&catalog.full, path)?.iter().enumerate() {
        if row.pointer("/source/kind").and_then(Value::as_str) == Some("interior") {
            catalog.assert_row_sources(&format!("{path}/{index}"))?;
        }
    }
    interior_rows(&catalog.markers)
}

fn verify_original_model(catalog: &Value) -> TestResult {
    let placements = interior_rows(catalog)?;
    let [first, ..] = placements.as_slice() else {
        return Err("a physical placement using the fixture model helper".into());
    };
    let transform = proof::at(first, "/source/shipFrameTransform")?;
    assert_eq!(
        transform["containsEncryptedSource"], true,
        "the valid selected transform uses an encrypted model"
    );
    let selected = json!(format!("Data/{}", fixture::MODEL));
    let mut matrices = 0;
    for used in proof::uses(catalog, transform)? {
        if used.pointer("/location/namespace").and_then(Value::as_str)
            == Some("modelNodePlacementBytes")
            && used.pointer("/location/field").and_then(Value::as_str) == Some("localTransform")
        {
            assert_eq!(
                proof::source(catalog, used)?.pointer("/path/value"),
                Some(&selected),
                "the selected transform uses the physical model helper Entry"
            );
            matrices += 1;
        }
    }
    assert_eq!(
        matrices, 2,
        "the helper and parent supply two original matrices"
    );
    Ok(())
}

#[test]
fn default_interior_placement_query_preserves_the_canonical_markers() -> TestResult {
    let (_folder, archive) = fixture::archive(fixture::Case::Direct)?;
    let built = build_catalog(&archive, &common::options())?;
    let envelope: Value = serde_json::from_slice(built.json())?;
    let catalog = proof::at(&envelope, "/catalog")?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let sdk = session.read_facility_interior_placements(0, None)?;
    assert_eq!(
        serde_json::to_value(&sdk.rows)?,
        serde_json::to_value(interior_rows(catalog)?)?,
        "the default placement rows preserve the catalog values, states and encryption markers"
    );
    assert_eq!(
        serde_json::to_value(&sdk.coverage.rows)?,
        *proof::at(catalog, "/placements/facilityInteriorCoverage")?,
        "the default placement query preserves the coverage markers"
    );
    assert_marker_inventory(&sdk.coverage.source_inventory);
    Ok(())
}
