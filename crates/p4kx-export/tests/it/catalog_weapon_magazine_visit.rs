// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    self, EquipmentVisitSummary, WeaponMagazineSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, DataForgeEntry};
use p4kx_testkit::{DataForgeBuilder, TestRecord};
use serde_json::{Value, json};

use super::{fixture, source};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const ROWS: &str = "/projections/weaponMagazineResolutions/rows";
const ALIAS: u32 = 6;
const UNREADABLE: u32 = 8;
const PERSONAL_INSTANCE: u16 = 1;
const SECONDARY: u32 = 5;
const OWNERS: [u32; 4] = [
    source::DIRECT_INDEX,
    source::PERSONAL_INDEX,
    source::PRIMARY_INDEX,
    SECONDARY,
];
const ALIASED_OWNERS: [u32; 5] = [OWNERS[0], OWNERS[1], OWNERS[2], OWNERS[3], ALIAS];

fn database() -> DataForgeBuilder {
    fixture::magazine_database(fixture::MagazineCase::Resolved)
        .record(
            TestRecord::new(
                fixture::PERSONAL,
                "EntityClassDefinition",
                "EntityClassDefinition.MagazineAlias",
                "libs/foundry/records/entities/scitem/ships/magazine_alias.xml",
            )
            .with_instance_index(PERSONAL_INSTANCE),
        )
        .record(
            TestRecord::new(
                fixture::PERSONAL,
                "EntityClassDefinition",
                "EntityClassDefinition.ExcludedMagazineActor",
                "libs/foundry/records/actor/actors/magazine_actor.xml",
            )
            .with_instance_index(u16::MAX),
        )
        .record(
            TestRecord::new(
                0xfa11,
                "EntityClassDefinition",
                "EntityClassDefinition.UnreadableMagazineOwner",
                "libs/foundry/records/entities/scitem/ships/unreadable_magazine.xml",
            )
            .with_instance_index(u16::MAX),
        )
}

#[test]
fn magazine_visitor_matches_marker_catalog_rows_and_resolves_original_sources() -> TestResult {
    let builder = fixture::magazine_database(fixture::MagazineCase::Resolved);
    for origin in [DcbOrigin::Plain, DcbOrigin::Encrypted] {
        let (_folder, archive) = common::open(&builder, origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalogs = FixtureCatalogs::build(&archive, &entry, common::options())?;
        let session = CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;

        let mut rows = Vec::new();
        let mut seen = Vec::new();
        let summary = session.visit_weapon_magazine_resolutions(
            CatalogRecordSelection::All,
            None,
            |index, snapshot| -> TestResult {
                seen.push(index);
                assert_marker_inventory(snapshot.source_inventory());
                for row in snapshot.rows() {
                    rows.push(serde_json::to_value(row)?);
                }
                Ok(())
            },
        )?;
        assert_eq!(
            rows.as_slice(),
            proof::rows(&catalogs.markers, ROWS)?,
            "complete canonical row order and values"
        );
        for index in 0..rows.len() {
            catalogs.assert_row_sources(&format!("{ROWS}/{index}"))?;
        }
        check_summary(&summary, &seen, &OWNERS, &[]);
    }
    Ok(())
}

#[test]
fn magazine_visitor_preserves_aliases_empty_owners_and_scoped_unreadable_inputs() -> TestResult {
    let guid = CatalogRecordSelection::Guid(common::guid(fixture::PERSONAL).parse()?);
    let absent = CatalogRecordSelection::Guid(common::guid(0xabba).parse()?);
    let cases: [(CatalogRecordSelection, &[u32], &[u32]); 4] = [
        (CatalogRecordSelection::All, &ALIASED_OWNERS, &[UNREADABLE]),
        (guid, &[source::PERSONAL_INDEX, ALIAS], &[]),
        (CatalogRecordSelection::RecordIndex(ALIAS), &[ALIAS], &[]),
        (absent, &[], &[]),
    ];
    for origin in [DcbOrigin::Plain, DcbOrigin::Encrypted] {
        let encrypted = matches!(origin, DcbOrigin::Encrypted);
        let (_folder, archive) = common::open(&database(), origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let session = CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        for (selection, expected, unreadable) in cases {
            check_selected(&parsed, selection, expected, unreadable, encrypted)?;
        }
    }
    Ok(())
}

fn check_selected(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    expected: &[u32],
    unreadable: &[u32],
    encrypted: bool,
) -> TestResult {
    let mut seen = Vec::new();
    let summary = parsed.visit_weapon_magazine_resolutions(
        selection,
        None,
        |index, snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            parsed.with_weapon_magazine_resolutions(index, None, |point| {
                assert_eq!(
                    payload(snapshot),
                    payload(&point),
                    "visited row values and inventory match the point query"
                );
                assert_eq!(
                    snapshot.coverage(),
                    point.coverage(),
                    "visited coverage matches the point query"
                );
            })?;
            assert!(
                snapshot.requested_languages().is_empty(),
                "magazine routes need no localization"
            );
            for row in snapshot.rows() {
                assert_eq!(
                    row.owner().record_index().value(),
                    Some(&index),
                    "each row keeps its physical owner"
                );
                assert_eq!(
                    row.outcome().origin().contains_encrypted_source(),
                    Some(encrypted),
                    "the route keeps the payload marker"
                );
                assert!(
                    row.outcome().origin().source_set_complete(),
                    "an unrelated unreadable owner cannot weaken this complete route"
                );
            }
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&summary, &seen, expected, unreadable);
    Ok(())
}

fn check_summary(
    summary: &EquipmentVisitSummary,
    seen: &[u32],
    expected: &[u32],
    unreadable: &[u32],
) {
    assert_eq!(
        seen, expected,
        "canonical Item owners remain in physical Record order"
    );
    assert_eq!(
        summary.owner_count(),
        expected.len(),
        "empty callbacks count as readable owners"
    );
    assert_eq!(
        summary.row_count(),
        expected
            .iter()
            .filter(|&&index| matches!(
                index,
                source::DIRECT_INDEX | source::PERSONAL_INDEX | ALIAS
            ))
            .count(),
        "projected routes count separately from owners without a primary route"
    );
    assert_eq!(
        summary.coverage().unreadable_bodies,
        unreadable,
        "only admitted unreadable owners affect coverage"
    );
}

fn payload(snapshot: &WeaponMagazineSnapshot<'_>) -> Value {
    json!({"rows": snapshot.rows(), "provenance": snapshot.source_inventory()})
}

#[test]
fn magazine_visitor_stops_on_failure_and_cancellation_and_allows_reuse() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut seen = Vec::new();
    let failed = parsed.visit_weapon_magazine_resolutions(
        CatalogRecordSelection::All,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Err("the consumer stopped".into())
        },
    );
    assert_eq!(
        seen,
        [source::DIRECT_INDEX],
        "a caller failure stops before the next owner"
    );
    assert_eq!(
        failed.err().map(|error| error.to_string()).as_deref(),
        Some("the consumer stopped"),
        "the visitor returns the caller error"
    );
    check_cancel(&parsed);
    seen.clear();
    let summary = parsed.visit_weapon_magazine_resolutions(
        CatalogRecordSelection::All,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&summary, &seen, &ALIASED_OWNERS, &[UNREADABLE]);
    Ok(())
}

fn check_cancel(parsed: &ParsedCatalogQueries<'_>) {
    let cancel = CancelToken::new();
    let mut seen = Vec::new();
    let cancelled = parsed.visit_weapon_magazine_resolutions(
        CatalogRecordSelection::All,
        Some(&cancel),
        |index, _| -> Result<(), CatalogError> {
            seen.push(index);
            cancel.cancel();
            Ok(())
        },
    );
    assert_eq!(
        seen,
        [source::DIRECT_INDEX],
        "cancellation stops before the next owner"
    );
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "the visitor returns cancellation"
    );
}

#[test]
fn archive_and_decoded_entry_magazine_visitors_preserve_physical_selection() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let selection = CatalogRecordSelection::RecordIndex(ALIAS);
    let mut seen = Vec::new();
    let summary = equipment::visit_weapon_magazine_resolutions(
        &archive,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&summary, &seen, &[ALIAS], &[]);
    seen.clear();
    let summary = equipment::visit_weapon_magazine_resolutions_from(
        &archive,
        &entry,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&summary, &seen, &[ALIAS], &[]);
    Ok(())
}
