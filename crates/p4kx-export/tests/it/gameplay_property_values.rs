// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    GameplayPropertySnapshot, GameplayPropertyValues, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus, Language};
use p4kx_testkit::{TestType, TestValue};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::gameplay_v3_schema as schema;
use crate::gameplay_v3_values as fixture;
use crate::sdk_marker_values;

#[test]
fn gameplay_property_values_keep_aliases_and_skip_unneeded_locales() -> TestResult {
    let (_folder, archive) = super::localization_selection_archive()?;
    let entry = DataForgeEntry::read(&archive)?;
    let guid = entry.open()?.record(0).ok_or("property")?.guid();
    let languages = CatalogLanguageSelection::Selected(&[Language::French, Language::German]);
    let session = CatalogQuerySession::from_entry(&archive, &entry, languages, None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::Guid(guid),
        CatalogRecordSelection::RecordIndex(1),
        CatalogRecordSelection::RecordIndex(3),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        compare(&parsed, selection)?;
    }
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    compare(&parsed, CatalogRecordSelection::RecordIndex(2))?;
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "an unrelated record must not open the locked locale"
    );
    assert!(
        matches!(
            parsed
                .values_only()
                .read_gameplay_properties(CatalogRecordSelection::Guid(guid), None),
            Err(CatalogError::LoadTexts(_))
        ),
        "a required locale failure must reach the caller"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            parsed
                .values_only()
                .read_gameplay_properties(CatalogRecordSelection::All, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancellation precedes any locale access"
    );
    Ok(())
}

#[test]
fn gameplay_property_values_retain_nested_transformations_and_unreadable_slots() -> TestResult {
    let condition = fixture::item_type(
        vec![TestValue::Raw(u32::MAX.to_le_bytes().to_vec())],
        vec![TestValue::text("SyntheticSub")],
    );
    let database = schema::schema().record(
        fixture::record(fixture::FIRST, "Primary", fixture::recursive()).value(
            "nameOverrides",
            TestValue::Array(vec![fixture::name_override("@resource_name", condition)]),
        ),
    );
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let checked = parsed.read_gameplay_properties(all, None)?;
    assert_eq!(
        checked.coverage.incomplete_fields,
        [0],
        "checked field diagnostics"
    );
    let values = parsed.values_only().read_gameplay_properties(all, None)?;
    check(&checked, &values)?;
    let [row] = values.rows.as_slice() else {
        return Err("one property with an unreadable override slot".into());
    };
    let index = &row.source.record_index;
    assert_eq!(index.value(), Some(&0), "physical index");
    assert_eq!(
        index.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed header"
    );
    assert_eq!(
        index.origin().contains_encrypted_source(),
        None,
        "no encryption assertion"
    );
    assert!(!index.origin().source_set_complete(), "no source receipt");
    let row = serde_json::to_value(row)?;
    let slot = row.pointer("/nameOverrides/value/0/value/payload/value/condition/value/payload/value/matchItemTypes/value/0")
        .ok_or("unreadable original enum occurrence")?;
    assert_eq!(slot["state"], "unreadable", "preserved failure");
    assert_eq!(
        slot["evidence"], "unassessed",
        "no marker on the rejected slot"
    );
    Ok(())
}

#[test]
fn gameplay_property_values_keep_physical_body_failures() -> TestResult {
    let database = schema::custom(schema::property().declared_size(1), TestType::Single).record(
        fixture::record(
            fixture::FIRST,
            "Primary",
            fixture::scale(TestValue::Single(1.25)),
        ),
    );
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let values = parsed.values_only().read_gameplay_properties(all, None)?;
    assert_eq!(
        values.selection.unreadable_bodies,
        [0],
        "failed physical owner"
    );
    assert!(values.rows.is_empty(), "failed owner has no row");
    check(&parsed.read_gameplay_properties(all, None)?, &values)
}

fn compare(parsed: &ParsedCatalogQueries<'_>, selection: CatalogRecordSelection) -> TestResult {
    let values = parsed
        .values_only()
        .read_gameplay_properties(selection, None)?;
    let checked = parsed.read_gameplay_properties(selection, None)?;
    check(&checked, &values)
}

fn check(checked: &GameplayPropertySnapshot, values: &GameplayPropertyValues) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "source checks were skipped"
    );
    assert_eq!(values.build, checked.build, "Archive build");
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability)?,
        "availability"
    );
    assert_eq!(
        values.requested_languages, checked.requested_languages,
        "requested languages"
    );
    assert_eq!(
        values.available_languages, checked.available_languages,
        "available languages"
    );
    assert_eq!(
        values.localization_notes, checked.localization_notes,
        "locale diagnostics"
    );
    assert_eq!(
        values.selection.unreadable_headers, checked.coverage.unreadable_headers,
        "unreadable headers"
    );
    assert_eq!(
        values.selection.unreadable_bodies, checked.coverage.unreadable_bodies,
        "unreadable bodies"
    );
    assert_eq!(
        values.selection.skipped_leftovers, checked.coverage.skipped_leftovers,
        "skipped leftovers"
    );
    sdk_marker_values::check(&checked.rows, &values.rows)?;
    sdk_marker_values::check(&checked.public_names, &values.public_names)
}
