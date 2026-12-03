// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::read_facility_interior_coverage_from;
use p4kx_extraction::{DataForgeEntry, PhysicalSource, PhysicalSourceKind, SourceValueState};
use serde_json::Value;

use super::{TestResult, common, fixture, proof};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const COVERAGE: &str = "/placements/facilityInteriorCoverage";

#[test]
fn sdk_room_coverage_matches_one_physical_ship_and_avoids_models() -> TestResult {
    for case in [
        fixture::Case::Direct,
        fixture::Case::ItemRooms,
        fixture::Case::HelperFrame,
        fixture::Case::AmbiguousModel,
        fixture::Case::AmbiguousClass,
    ] {
        let (_folder, archive) = fixture::archive(case)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalog = FixtureCatalogs::build(&archive, &entry, common::options())?;
        let sdk = read_facility_interior_coverage_from(&archive, &entry, 0, None)?;
        assert_marker_inventory(&sdk.source_inventory);
        assert_eq!(
            sdk.root_state,
            SourceValueState::Present,
            "the selected Ship owns this scope"
        );
        assert_eq!(
            serde_json::to_value(&sdk.rows)?,
            *coverage_markers(&catalog)?,
            "the coverage-only route matches canonical Normal positions and findings"
        );
        if matches!(case, fixture::Case::AmbiguousClass) {
            assert!(
                !sdk.complete,
                "the physical class conflict is visible in the selected coverage"
            );
        }
        if matches!(case, fixture::Case::AmbiguousModel) {
            assert!(
                sdk.complete,
                "a model-helper ambiguity does not affect room coverage"
            );
        }
    }
    Ok(())
}

pub(super) fn coverage_markers(catalog: &FixtureCatalogs) -> TestResult<&Value> {
    for index in 0..proof::rows(&catalog.full, COVERAGE)?.len() {
        let sources = catalog.row_sources(&format!("{COVERAGE}/{index}"))?;
        assert!(
            sources.into_iter().all(|source| !is_fixture_hull(source)),
            "the original room coverage has no hull-model input"
        );
    }
    proof::at(&catalog.markers, COVERAGE)
}

fn is_fixture_hull(source: &PhysicalSource) -> bool {
    let PhysicalSourceKind::ArchiveEntry(entry) = source.kind() else {
        return false;
    };
    entry
        .path()
        .value()
        .and_then(|path| path.rsplit(['/', '\\']).next())
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("room_hull.cgf")
                || name.eq_ignore_ascii_case("room_hull.cgfm")
        })
}
