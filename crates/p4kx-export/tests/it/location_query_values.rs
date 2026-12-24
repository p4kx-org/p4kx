// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ptr;

use p4kx_export::catalog_queries::location_vocabulary::{
    LocationVocabularyFamily as Family, LocationVocabularyRows as Rows,
};
use p4kx_export::catalog_queries::starmap::InventoryRoute;
use p4kx_export::catalog_queries::{
    CanonicalText, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage,
    CatalogRecordSelection, DatasetAvailability, GameTextRef, ValueSelection,
};
use p4kx_export::{CatalogError, Filter};
use p4kx_extraction::{
    Archive, CancelToken, EvidenceMode, EvidenceStatus, Guid, Language, SourceValueState,
};
use p4kx_testkit::{TestEntry, TestRecord, TestStruct, TestType, TestValue};

use super::super::location_vocabulary::fixture as vocabulary;
use super::fixture;
use crate::commodity_v3_fixture::{self, DcbOrigin, TestResult};
use crate::location_inventories::fixture as inventories;
use crate::sdk_marker_values;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

fn check_selection(
    checked: &CatalogRecordCoverage,
    selection: &ValueSelection,
    status: &EvidenceStatus,
) -> TestResult {
    assert_eq!(
        serde_json::to_value(status)?,
        "unassessed",
        "query evidence"
    );
    assert_eq!(
        selection.unreadable_headers, checked.unreadable_headers,
        "headers"
    );
    assert_eq!(
        selection.unreadable_bodies, checked.unreadable_bodies,
        "bodies"
    );
    assert_eq!(
        selection.skipped_leftovers, checked.skipped_leftovers,
        "leftovers"
    );
    Ok(())
}

#[test]
fn location_entity_values_keep_physical_aliases_protected_texts_and_filters() -> TestResult {
    let (_folder, archive) = commodity_v3_fixture::open(&fixture::database(), DcbOrigin::Plain)?;
    let languages = [Language::French, Language::English, Language::German];
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let aliases =
        CatalogRecordSelection::Guid(commodity_v3_fixture::guid(fixture::DUPLICATE).parse()?);
    let filter = Filter::new("fixture_future");
    for (selection, filter, expected) in [
        (ALL, None, 3),
        (aliases, None, 2),
        (aliases, Some(&filter), 1),
        (CatalogRecordSelection::RecordIndex(2), Some(&filter), 0),
    ] {
        parsed.with_location_entity_declarations(selection, filter, None, |checked| {
            parsed.values_only().with_location_entity_declarations(
                selection,
                filter,
                None,
                |values| -> TestResult {
                    check_selection(&checked.coverage, &values.selection, &values.evidence)?;
                    assert_eq!(values.rows.len(), expected, "admitted declarations");
                    assert_eq!(values.build, checked.build, "Archive build");
                    assert!(
                        matches!(values.availability, DatasetAvailability::Available),
                        "family remains declared"
                    );
                    assert_eq!(
                        values.requested_languages, checked.requested_languages,
                        "locale request"
                    );
                    assert_eq!(
                        values.available_languages, checked.available_languages,
                        "readable locales"
                    );
                    assert_eq!(
                        values.localization_notes, checked.localization_notes,
                        "localization notes"
                    );
                    assert!(
                        values.public_names.is_empty(),
                        "delivery descriptions remain protected"
                    );
                    sdk_marker_values::check(&checked.game_texts, &values.game_texts)?;
                    sdk_marker_values::check(&checked.rows, &values.rows)
                },
            )?
        })??;
    }
    Ok(())
}

#[test]
fn location_entity_values_share_selected_locales_and_keep_query_notes() -> TestResult {
    let french = TestEntry::stored(
        Language::French.global_ini_path(),
        b"broken\nresource_name=Ex\xffmple\n",
    );
    let (_folder, archive) = commodity_v3_fixture::open_bytes_with_entries(
        fixture::database().build(),
        DcbOrigin::Plain,
        [french],
    )?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English, Language::French]),
        None,
    )?;
    let (notes, texts) = session.parsed(None)?.with_location_entity_declarations(
        ALL,
        None,
        None,
        |result| -> TestResult<_> {
            Ok((
                result.localization_notes,
                serde_json::to_value(result.game_texts)?,
            ))
        },
    )??;
    assert!(
        notes
            .iter()
            .any(|note| note.is_lossy() && note.skipped() == 1),
        "fixture locale issue"
    );
    session.with_localized_queries(None, |parsed| -> TestResult {
        parsed.with_location_entity_declarations(ALL, None, None, |checked| -> TestResult {
            assert_eq!(checked.localization_notes, notes, "checked notes");
            assert_eq!(
                serde_json::to_value(&checked.game_texts)?,
                texts,
                "locale source binding"
            );
            parsed.values_only().with_location_entity_declarations(
                ALL,
                None,
                None,
                |values| -> TestResult {
                    assert_eq!(values.localization_notes, notes, "values notes");
                    assert!(
                        ptr::eq(english(&checked.game_texts)?, english(&values.game_texts)?),
                        "both projections borrow the same selected translation"
                    );
                    sdk_marker_values::check(&checked.game_texts, &values.game_texts)
                },
            )?
        })?
    })
}

fn english<'text>(texts: &'text [CanonicalText<'_, GameTextRef>]) -> TestResult<&'text str> {
    let [description] = texts else {
        return Err("one delivery description".into());
    };
    let forms = description
        .translations()
        .value()
        .and_then(|translations| translations.get(Language::English.code()))
        .ok_or("English translation")?;
    Ok(forms
        .source_text
        .value()
        .ok_or("English source text")?
        .as_ref())
}

#[test]
fn location_inventory_values_keep_duplicate_registrations_and_physical_failures() -> TestResult {
    const INVENTORY: &str = "LandingZoneInventory";
    let database = inventories::database(&[20, 10, 20], &[(20, 10), (10, 99)]).record(
        TestRecord::new(1, INVENTORY, "Unreadable", "broken.xml").with_instance_index(u16::MAX),
    );
    let (_folder, archive) = commodity_v3_fixture::open(&database, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    parsed
        .values_only()
        .with_location_inventories(ALL, None, |values| -> TestResult {
            assert!(
                matches!(values.scope, CatalogRecordSelection::All),
                "declaring Record scope"
            );
            assert_eq!(
                values.selection.unreadable_bodies,
                [4],
                "failed physical owner"
            );
            let [row] = values.rows.as_slice() else {
                return Err("one readable inventory".into());
            };
            let index = row.location_index();
            let start: Guid = commodity_v3_fixture::guid(20).parse()?;
            assert!(
                index.registration_slots(start).eq([0, 2]),
                "both registrations"
            );
            assert!(
                matches!(index.resolve(start), InventoryRoute::Incomplete(_)),
                "dangling redirect"
            );
            parsed.with_location_inventories(ALL, None, |checked| {
                assert_eq!(values.build.as_ref(), checked.build(), "Archive build");
                check_selection(checked.coverage(), &values.selection, &values.evidence)?;
                sdk_marker_values::check(checked.rows(), &values.rows)
            })?
        })??;
    Ok(())
}

#[test]
fn location_vocabulary_values_keep_empty_definitions_repeated_slots_and_invalid_cells() -> TestResult
{
    const SLOT: &str = "LocationResourceSlot";
    const FLAG: &str = "autoConsumeIfPlayerAtLocation";
    let database = vocabulary::template_database("MissionLocationData")
        .structure(TestStruct::new(SLOT).field(FLAG, TestType::Int32))
        .record(
            TestRecord::new(42, SLOT, "FixtureSlot", "fixture/slot.xml")
                .value(FLAG, TestValue::Int32(-4)),
        );
    let (_folder, archive) = commodity_v3_fixture::open(&database, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    for family in [
        Family::Classes,
        Family::Functions,
        Family::Sizes,
        Family::ResourceSlots,
        Family::ClassRegistries,
        Family::FunctionRegistries,
        Family::SizeRegistries,
    ] {
        parsed.with_location_vocabulary(family, ALL, None, |checked| {
            parsed.values_only().with_location_vocabulary(
                family,
                ALL,
                None,
                |values| -> TestResult {
                    assert_eq!(values.build, checked.build, "Archive build");
                    assert!(
                        matches!(values.availability, DatasetAvailability::Available),
                        "family {family:?}"
                    );
                    check_selection(&checked.coverage, &values.selection, &values.evidence)?;
                    check_vocabulary(&checked.rows, &values.rows)
                },
            )?
        })??;
    }
    Ok(())
}

fn check_vocabulary(checked: &Rows<'_>, values: &Rows<'_>) -> TestResult {
    match (checked, values) {
        (Rows::Classes(reference), Rows::Classes(rows)) => {
            sdk_marker_values::check(reference, rows)
        }
        (Rows::Functions(reference), Rows::Functions(rows))
        | (Rows::Sizes(reference), Rows::Sizes(rows)) => {
            let [row] = rows.as_slice() else {
                return Err("one empty dictionary entry".into());
            };
            let origin = row.source().record_index().origin();
            assert_eq!(
                origin.evidence_mode(),
                EvidenceMode::ValuesOnly,
                "sparse row"
            );
            assert!(!origin.source_set_complete(), "no completeness claim");
            sdk_marker_values::check(reference, rows)
        }
        (Rows::ResourceSlots(reference), Rows::ResourceSlots(rows)) => {
            let [row] = rows.as_slice() else {
                return Err("one resource slot".into());
            };
            assert_eq!(
                row.auto_consume_if_player_at_location().state(),
                SourceValueState::Invalid,
                "wrong flag type"
            );
            assert_eq!(
                row.resource_slot_tag().state(),
                SourceValueState::Absent,
                "missing Tag"
            );
            sdk_marker_values::check(reference, rows)
        }
        (Rows::ClassRegistries(reference), Rows::ClassRegistries(rows))
        | (Rows::FunctionRegistries(reference), Rows::FunctionRegistries(rows))
        | (Rows::SizeRegistries(reference), Rows::SizeRegistries(rows)) => {
            sdk_marker_values::check(reference, rows)
        }
        _ => Err("inconsistent vocabulary family".into()),
    }
}

#[test]
fn location_values_keep_locale_access_and_cancellation_checks() -> TestResult {
    const ENTITY: &str = "LocationEntityDeclaration";
    let unreadable =
        TestRecord::new(1, ENTITY, "Broken", "fixture/broken.xml").with_instance_index(u16::MAX);
    let database = fixture::database().record(unreadable);
    let (_folder, original) = commodity_v3_fixture::open(&database, DcbOrigin::Plain)?;
    let archive = Archive::open(original.path())?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let mut called = false;
    let locked = values.with_location_entity_declarations(ALL, None, None, |_| called = true);
    assert!(
        matches!(locked, Err(CatalogError::LoadTexts(_))),
        "requested locale needs its key"
    );
    assert!(!called, "locked locale prevents delivery");
    let broken = CatalogRecordSelection::RecordIndex(5);
    values.with_location_entity_declarations(broken, None, None, |empty| {
        assert_eq!(empty.selection.unreadable_bodies, [5], "unreadable owner");
        assert!(empty.available_languages.is_empty(), "no readable owners");
    })?;
    let filter = Filter::new("no_matching_entity");
    values.with_location_entity_declarations(ALL, Some(&filter), None, |empty| {
        assert!(
            empty.available_languages.is_empty(),
            "empty selection reads no locale"
        );
        assert!(
            matches!(empty.evidence, EvidenceStatus::Unassessed),
            "empty result status"
        );
    })?;
    let cancel = CancelToken::new();
    let result = values.with_location_vocabulary(Family::ResourceSlots, ALL, Some(&cancel), |_| {
        cancel.cancel();
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    let result = values.with_location_inventories(ALL, Some(&cancel), |_| called = true);
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "pre-cancellation"
    );
    assert!(!called, "a cancelled request cannot deliver rows");
    Ok(())
}

#[test]
fn location_values_reject_archive_changes_after_delivery() -> TestResult {
    let (folder, original) = commodity_v3_fixture::open(&fixture::database(), DcbOrigin::Plain)?;
    p4kx_testkit::write_build_manifest(folder.path(), "test-main", "5.0.0", "12345", "fixture")?;
    let archive = Archive::open(original.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut updated = Ok(());
    let result = parsed
        .values_only()
        .with_location_entity_declarations(ALL, None, None, |_| {
            updated = p4kx_testkit::write_build_manifest(
                folder.path(),
                "test-main",
                "5.0.0",
                "123456",
                "fixture",
            );
        });
    updated?;
    assert!(
        matches!(result, Err(CatalogError::ArchiveChanged(_))),
        "post-callback Archive check"
    );
    Ok(())
}
