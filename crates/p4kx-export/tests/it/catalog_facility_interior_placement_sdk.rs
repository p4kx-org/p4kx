// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::equipment::{
    FacilityInstance, FacilityInteriorPlacementSnapshot, FacilityKind, InteriorFindingKind,
    ShipFacilityPlacementSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::{DataForgeEntry, SourceValueState};
use serde_json::{Value, json};

use super::scoped_coverage::coverage_markers;
use super::{TestResult, common, fixture, interior_rows, proof};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[test]
fn ship_facilities_join_both_paths_without_collapsing_repeated_rooms() -> TestResult {
    let (_folder, archive) = fixture::archive(fixture::Case::Devices)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let snapshot = parsed.read_ship_facility_placements(0, None)?;
    assert_marker_inventory(&snapshot.coverage.source_inventory);
    check_devices(&snapshot.rows)?;
    let response = serde_json::to_value(&snapshot)?;
    assert_eq!(response["version"], 1);
    assert_eq!(response["complete"], snapshot.is_complete());
    assert_eq!(response["coverage"]["shipRecordIndex"], 0);
    assert!(response["coverage"].get("sourceInventory").is_none());
    assert_eq!(
        response["rows"][0]["configurations"][0]["family"],
        "crafter"
    );
    let mut separate = parsed.read_loadout_facility_placements(0, None)?.rows;
    separate.extend(parsed.read_facility_interior_placements(0, None)?.rows);
    let expected = serde_json::to_value(separate)?;
    check_queries(&parsed, &snapshot, &expected)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = common::options();
    options.publication_mode = p4kx_export::CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    assert_eq!(
        proof::at(&catalog.markers, "/placements/facilityInstances/rows")?,
        &expected,
        "the canonical catalog preserves both placement paths and markers"
    );
    let path = "/configurations/facilities/rows";
    let rows = proof::rows(&catalog.full, path)?;
    assert_eq!(
        rows.len(),
        4,
        "the mounted class and room class keep distinct component definitions"
    );
    for index in 0..rows.len() {
        catalog.assert_row_sources(&format!("{path}/{index}"))?;
    }
    let attachments = proof::rows(
        &catalog.full,
        "/configurations/itemAttachmentConstraints/rows",
    )?;
    assert_eq!(attachments.len(), 2, "the panel remains an attachment");
    Ok(())
}

#[test]
fn ship_facilities_include_gateway_components_outside_item_families() -> TestResult {
    use p4kx_export::catalog_queries::CatalogRecordSelection;

    let (_folder, archive) = fixture::archive(fixture::Case::Gateway)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let snapshot = parsed.read_ship_facility_placements(0, None)?;
    let rooms: Vec<_> = snapshot
        .rows
        .iter()
        .filter(|row| row.interior_placement().is_some())
        .collect();
    assert_eq!(rooms.len(), 4);
    assert!(rooms.iter().all(|row| {
        row.facilities()
            .map(|(kind, _)| kind)
            .eq([FacilityKind::TransportGatewayControlPanel])
    }));
    let owners =
        parsed.with_facilities(CatalogRecordSelection::RecordIndex(2), None, |snapshot| {
            snapshot
                .rows()
                .iter()
                .flat_map(|owner| {
                    owner.facilities.iter().map(|facility| {
                        assert!(facility.surgery_names().is_none());
                        facility.kind()
                    })
                })
                .collect::<Vec<_>>()
        })?;
    assert_eq!(owners, [FacilityKind::TransportGatewayControlPanel]);
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = common::options();
    options.publication_mode = p4kx_export::CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    assert_eq!(
        proof::at(&catalog.markers, "/placements/facilityInstances/rows")?,
        &serde_json::to_value(snapshot.rows)?
    );
    let definitions = proof::rows(&catalog.full, "/configurations/facilities/rows")?;
    assert_eq!(definitions.len(), 2);
    assert_eq!(definitions[1]["kind"], "transportGatewayControlPanel");
    catalog.assert_row_sources("/configurations/facilities/rows/1")?;
    Ok(())
}

fn check_devices(rows: &[FacilityInstance]) -> TestResult {
    let [mounted, rooms @ ..] = rows else {
        return Err("expected a mounted device".into());
    };
    assert!(
        mounted.loadout_position().is_some(),
        "the first placement is mounted"
    );
    assert!(
        mounted
            .facilities()
            .map(|(kind, _)| kind)
            .eq([FacilityKind::Crafter]),
        "the mounted item is a crafter"
    );
    let mut slots = Vec::new();
    for row in rooms {
        let placement = row.interior_placement().ok_or("room placement")?;
        assert_eq!(
            placement.instance_guids().count(),
            1,
            "the instance identifier stays separate from its class"
        );
        slots.push(
            placement
                .object_container_ordinal()
                .and_then(|slot| slot.value())
                .copied(),
        );
        let kinds: Vec<_> = row.facilities().map(|(kind, _)| kind).collect();
        assert_eq!(kinds.len(), 3, "each linked component occurs once");
        for expected in [
            FacilityKind::Crafter,
            FacilityKind::ControlPanel,
            FacilityKind::TransportGatewayControlPanel,
        ] {
            assert!(
                kinds.contains(&expected),
                "each component retains its own classification"
            );
        }
    }
    assert_eq!(
        slots,
        [Some(0), Some(0), Some(1), Some(1)],
        "two physical entities occur independently in both room slots"
    );
    Ok(())
}

fn check_queries(
    parsed: &ParsedCatalogQueries<'_>,
    snapshot: &ShipFacilityPlacementSnapshot,
    expected: &Value,
) -> TestResult {
    assert_eq!(
        serde_json::to_value(&snapshot.rows)?,
        *expected,
        "combined and separate markers agree"
    );
    let summary = parsed.visit_ship_facility_placements(None, |visited| -> TestResult {
        assert_eq!(
            serde_json::to_value(&visited.rows)?,
            *expected,
            "visitor and selected placements agree"
        );
        Ok(())
    })?;
    assert_eq!(
        summary.placement_count, 5,
        "both branches count towards the visit totals"
    );
    let unknown = parsed.read_ship_facility_placements(u32::MAX, None)?;
    assert!(
        !unknown.is_complete() && unknown.rows.is_empty(),
        "an unknown root cannot prove absence"
    );
    Ok(())
}

#[test]
fn ship_facilities_keep_ambiguous_room_coverage() -> TestResult {
    let (_folder, archive) = fixture::archive(fixture::Case::AmbiguousClass)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let snapshot = session.read_ship_facility_placements(0, None)?;
    assert!(
        !snapshot.is_complete(),
        "ambiguous room classes cannot prove absence"
    );
    let room = snapshot.coverage.rows.first().ok_or("room coverage")?;
    assert_eq!(
        room.containers().len(),
        1,
        "the opened root remains available"
    );
    assert!(
        room.findings()
            .iter()
            .any(|finding| matches!(finding.kind, InteriorFindingKind::AmbiguousClass)),
        "the class ambiguity remains visible"
    );
    Ok(())
}

#[test]
fn sdk_interior_placements_match_the_canonical_ship_rows_and_sources() -> TestResult {
    for (case, count, attached) in [
        (fixture::Case::Direct, 2, false),
        (fixture::Case::RepeatedStream, 4, false),
        (fixture::Case::ItemRooms, 4, true),
        (fixture::Case::HelperFrame, 2, false),
        (fixture::Case::HelperRepeatsRotation, 2, false),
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

fn wire_rows(sdk: &FacilityInteriorPlacementSnapshot) -> TestResult<Value> {
    // The catalog stores the JSON spelling of f32 coordinates, while to_value widens them.
    Ok(serde_json::from_slice(&serde_json::to_vec(&sdk.rows)?)?)
}

fn verify_wire_and_evidence(
    sdk: &FacilityInteriorPlacementSnapshot,
    catalog: &FixtureCatalogs,
    case: fixture::Case,
) -> TestResult {
    assert_marker_inventory(&sdk.coverage.source_inventory);
    assert_eq!(
        wire_rows(sdk)?,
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
        wire_rows(&sdk)?,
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
