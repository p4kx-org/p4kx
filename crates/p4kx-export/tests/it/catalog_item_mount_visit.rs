// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, equipment,
};
use p4kx_export::{CatalogError, CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestLoadout, TestLoadoutEntry, TestPort};
use serde_json::Value;

use crate::catalog_facility_instance_fixture as fleet;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs;
use crate::variants_fixture::item_rank;

fn canonical(archive: &Archive) -> TestResult<Value> {
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..common::options()
    };
    let built = p4kx_export::build_catalog(archive, &options)?;
    sdk_fixture_catalogs::marker_payload(built.json())
}

pub(super) fn single_vehicle(flags: &str) -> DataForgeBuilder {
    let vehicle = TestEntity::new(
        fleet::SHIP,
        "FixtureHost",
        "libs/foundry/records/entities/spaceships/fixture_host.xml",
    )
    .vehicle("", "")
    .port(TestPort::new("seat").flags(flags))
    .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
        "seat",
        fleet::SEAT,
    )]));
    let seat = TestEntity::new(
        fleet::SEAT,
        "FixtureSeat",
        "libs/foundry/records/entities/scitem/fixture/seat.xml",
    )
    .attach_type("Misc");
    p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(vehicle.record())
        .record(seat.record())
}

#[test]
fn single_vehicle_preserves_original_and_normalized_mount_flags() -> TestResult {
    let flags = "  $EdItAbLe   swaponly  ";
    let (_directory, archive) = common::open(&single_vehicle(flags), DcbOrigin::Encrypted)?;
    let catalog = canonical(&archive)?;
    let [expected] = proof::rows(&catalog, "/items")? else {
        return Err("expected one canonical seat".into());
    };
    let summary = equipment::visit_items_with_default_mounts(
        &archive,
        CatalogRecordSelection::RecordIndex(1),
        None,
        |_, row| -> TestResult {
            assert_eq!(&serde_json::to_value(row)?, expected, "canonical seat");
            let mounts = row.default_mount_editability();
            let value = mounts.value().ok_or("observed seat placement")?;
            assert_eq!(value.counts.editable, 1, "normalized editability");
            assert_eq!(value.counts.swap_only, 1, "independent swap condition");
            let Some([placement]) = value.mounts.as_deref() else {
                return Err("expected one seat placement".into());
            };
            assert_eq!(
                placement.raw_flags.value().map(String::as_str),
                Some(flags),
                "the original text keeps whitespace, spelling and prefix"
            );
            assert_eq!(
                placement.raw_flags.origin().contains_encrypted_source(),
                Some(true),
                "the original flag text keeps its encryption marker"
            );
            Ok(())
        },
    )?;
    assert_eq!(summary.items.row_count, 1, "one selected seat");
    assert_eq!(summary.fleet.owner_count, 1, "single-owner resolution");
    assert_eq!(summary.mounts.vehicle_records, 1, "one observed vehicle");
    Ok(())
}

#[test]
fn mount_visit_matches_every_marker_row_and_reports_unresolved_siblings() -> TestResult {
    let (_directory, archive) = common::open(&fleet::database(), DcbOrigin::Encrypted)?;
    let catalog = canonical(&archive)?;
    let expected = proof::rows(&catalog, "/items")?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut rows = Vec::new();
    let summary = parsed.visit_items_with_default_mounts(
        CatalogRecordSelection::All,
        None,
        |index, row| -> TestResult {
            assert_eq!(
                row.source().source().record_index().value(),
                Some(&index),
                "callback index identifies the physical row"
            );
            rows.push(serde_json::to_value(row)?);
            Ok(())
        },
    )?;
    assert!(!expected.is_empty(), "fleet fixture contains items");
    assert_eq!(
        rows, expected,
        "all marker fields and physical ordering match the catalog"
    );
    assert_eq!(
        summary.items.row_count,
        expected.len(),
        "every canonical row was delivered"
    );
    assert_eq!(
        summary.items.provenance.inventory().source_count(),
        0,
        "no source inventory in marker mode"
    );
    assert_eq!(
        summary.items.provenance.inventory().use_count(),
        0,
        "no source uses in marker mode"
    );
    assert_eq!(
        summary.fleet.row_count, 2,
        "both vehicle loadouts were read"
    );
    assert_eq!(
        summary.mounts.vehicle_records, 2,
        "both vehicles contributed to the survey"
    );
    assert_eq!(
        summary.mounts.unresolved_ports, 1,
        "the dangling sibling remains visible in coverage"
    );
    Ok(())
}

#[test]
fn selecting_one_seat_keeps_both_vehicles_and_the_encrypted_ancestor() -> TestResult {
    let (_directory, archive) = fleet::encrypted_xml_archive()?;
    let catalog = canonical(&archive)?;
    let guid = common::guid(fleet::SEAT);
    let expected = proof::rows(&catalog, "/items")?
        .iter()
        .find(|row| row.pointer("/guid/value").and_then(Value::as_str) == Some(guid.as_str()))
        .ok_or("canonical seat")?;
    let selection = CatalogRecordSelection::Guid(guid.parse()?);
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let summary =
        session.visit_items_with_default_mounts(selection, None, |_, row| -> TestResult {
            check_surveyed_seat(row, expected)
        })?;
    assert_eq!(
        summary.items.row_count, 1,
        "only the selected seat is returned"
    );
    assert_eq!(
        summary.fleet.owner_count, 2,
        "item selection leaves fleet admission intact"
    );
    assert_eq!(
        summary.mounts.vehicle_records, 2,
        "both vehicle rows were observed"
    );

    let cheap = session.visit_items(selection, None, |_, row| -> TestResult {
        let field = row.default_mount_editability();
        assert_eq!(
            field.state(),
            SourceValueState::Unreadable,
            "the cheap visit skips the survey"
        );
        assert!(
            field.value().is_none(),
            "an unsurveyed fleet has no known count"
        );
        assert!(
            !field.origin().source_set_complete(),
            "unsurveyed origins remain incomplete"
        );
        Ok(())
    })?;
    assert_eq!(cheap.row_count, 1, "the cheap visit also returned the seat");
    Ok(())
}

fn check_surveyed_seat(row: &equipment::Item<'_>, expected: &Value) -> TestResult {
    assert_eq!(
        &serde_json::to_value(row)?,
        expected,
        "the selected seat keeps its complete canonical row"
    );
    assert_eq!(
        row.source()
            .source()
            .guid()
            .origin()
            .contains_encrypted_source(),
        Some(false),
        "the seat definition itself is plain"
    );
    let field = row.default_mount_editability();
    assert_eq!(
        field.state(),
        SourceValueState::Present,
        "the fleet was surveyed"
    );
    assert_eq!(
        field.origin().contains_encrypted_source(),
        Some(true),
        "the encrypted XML ancestor contributes to the seat placements"
    );
    assert!(
        field.origin().source_uses_refs().is_empty(),
        "the marker carries no detailed use references"
    );
    let value = field.value().ok_or("surveyed seat")?;
    assert_eq!(
        value.vehicle_record_count, 2,
        "both physical vehicles contribute"
    );
    assert_eq!(
        value.mounts.as_ref().ok_or("individual mounts")?.len(),
        3,
        "direct and nested seat occurrences survive narrowing"
    );
    Ok(())
}

#[test]
fn decoded_entry_visit_confirms_an_empty_fleet_for_every_physical_alias() -> TestResult {
    let (_directory, archive) = common::open(&item_rank::database(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = canonical(&archive)?;
    let expected = proof::rows(&catalog, "/items")?;
    let mut rows = Vec::new();
    let summary = equipment::visit_items_with_default_mounts_from(
        &archive,
        &entry,
        CatalogRecordSelection::All,
        None,
        |_, row| -> TestResult {
            let field = row.default_mount_editability();
            assert_eq!(
                field.state(),
                SourceValueState::Present,
                "confirmed empty is a known result"
            );
            let value = field.value().ok_or("surveyed empty fleet")?;
            assert_eq!(
                value.vehicle_record_count, 0,
                "no vehicle contributes a mount"
            );
            assert!(
                value
                    .mounts
                    .as_ref()
                    .ok_or("empty occurrence list")?
                    .is_empty(),
                "confirmed empty includes an empty occurrence list"
            );
            rows.push(serde_json::to_value(row)?);
            Ok(())
        },
    )?;
    assert_eq!(expected.len(), 5, "all physical aliases are represented");
    assert_eq!(
        rows, expected,
        "the entire empty-fleet item projection matches the catalog"
    );
    assert_eq!(
        summary.items.row_count,
        expected.len(),
        "each physical alias was delivered"
    );
    assert_eq!(summary.fleet.owner_count, 0, "no fleet owner was admitted");
    assert_eq!(
        summary.mounts.vehicle_records, 0,
        "the survey found no vehicle rows"
    );
    Ok(())
}

#[test]
fn mount_visit_stops_on_callback_error_cancellation_or_foreign_input() -> TestResult {
    let (_directory, archive) = fleet::encrypted_xml_archive()?;
    let all = CatalogRecordSelection::All;
    let mut visited = 0;
    let stopped =
        equipment::visit_items_with_default_mounts(&archive, all, None, |_, _| -> TestResult {
            visited += 1;
            Err("stop after first item".into())
        });
    assert!(
        matches!(stopped, Err(error) if error.to_string() == "stop after first item"),
        "the caller receives its own error"
    );
    assert_eq!(visited, 1, "a visitor error stops delivery");

    let token = CancelToken::new();
    let mut visited = 0;
    let cancelled =
        equipment::visit_items_with_default_mounts(&archive, all, Some(&token), |_, _| {
            visited += 1;
            token.cancel();
            Ok::<(), CatalogError>(())
        });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "cancellation reaches the caller"
    );
    assert_eq!(visited, 1, "cancellation prevents the second callback");

    let (_other_dir, other) = common::open(&item_rank::database(), DcbOrigin::Plain)?;
    let foreign = DataForgeEntry::read(&other)?;
    let mut visited = 0;
    let rejected =
        equipment::visit_items_with_default_mounts_from(&archive, &foreign, all, None, |_, _| {
            visited += 1;
            Ok::<(), CatalogError>(())
        });
    assert!(
        matches!(rejected, Err(CatalogError::SourceOriginMismatch)),
        "foreign entry binding is rejected"
    );
    assert_eq!(visited, 0, "a foreign entry cannot supply a row");
    Ok(())
}
