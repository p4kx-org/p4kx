// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    BlueprintSnapshot, BlueprintValues, CatalogLanguageSelection, CatalogQuerySession,
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ValueSelection,
};
use p4kx_extraction::{CancelToken, EvidenceStatus, Language};
use p4kx_testkit::{DataForgeBuilder, TestStruct, TestType, TestValue};

use super::{blueprint_query_archive, blueprint_query_fixture as fixture};
use crate::category_lists_v3_fixture as taxonomy;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::crafting_detail_fixture as detail;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

fn check_selection(checked: &CatalogRecordCoverage, values: &ValueSelection) {
    assert_eq!(
        checked.unreadable_headers, values.unreadable_headers,
        "physical header failures"
    );
    assert_eq!(
        checked.unreadable_bodies, values.unreadable_bodies,
        "physical body failures"
    );
    assert_eq!(
        checked.skipped_leftovers, values.skipped_leftovers,
        "excluded records"
    );
}

#[test]
fn detached_taxonomy_keeps_ordered_slots_duplicates_and_unreadable_references() -> TestResult {
    let (_folder, archive) = common::open(&taxonomy::graph(), DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::Guid(common::guid(taxonomy::LIST).parse()?),
        CatalogRecordSelection::RecordIndex(1),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        let checked = parsed.read_blueprint_categories(selection, None)?;
        let data = parsed
            .values_only()
            .read_blueprint_categories(selection, None)?;
        assert!(
            matches!(data.evidence, EvidenceStatus::Unassessed),
            "category status"
        );
        check_selection(&checked.coverage, &data.selection);
        sdk_marker_values::check(&checked.rows, &data.rows)?;
        let checked = parsed.read_blueprint_category_lists(selection, None)?;
        let data = parsed
            .values_only()
            .read_blueprint_category_lists(selection, None)?;
        assert!(
            matches!(data.evidence, EvidenceStatus::Unassessed),
            "list status"
        );
        check_selection(&checked.coverage, &data.selection);
        sdk_marker_values::check(&checked.rows, &data.rows)?;
    }
    Ok(())
}

#[test]
fn malformed_category_lists_retain_invalid_arrays_and_slots() -> TestResult {
    for (schema, payload) in [
        (
            TestStruct::new(taxonomy::TYPE).field("categories", TestType::Int32),
            TestValue::Int32(42),
        ),
        (
            TestStruct::new(taxonomy::TYPE).array("categories", TestType::Int32),
            TestValue::Array(vec![TestValue::Int32(42)]),
        ),
    ] {
        let database =
            DataForgeBuilder::new()
                .version(8)
                .structure(schema)
                .record(taxonomy::listing(
                    taxonomy::LIST,
                    "Malformed",
                    taxonomy::LIST_FILE,
                    payload,
                ));
        let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
        let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        let checked = parsed.read_blueprint_category_lists(all, None)?;
        let values = parsed
            .values_only()
            .read_blueprint_category_lists(all, None)?;
        assert_eq!(checked.rows.len(), 1, "readable malformed list");
        assert_eq!(
            checked.coverage.incomplete_fields,
            [0],
            "invalid declaration"
        );
        assert!(
            matches!(values.evidence, EvidenceStatus::Unassessed),
            "list status"
        );
        check_selection(&checked.coverage, &values.selection);
        sdk_marker_values::check(&checked.rows, &values.rows)?;
    }
    Ok(())
}

#[test]
fn blueprint_values_retain_aliases_tiers_and_localized_presentation() -> TestResult {
    let database = fixture::database().record(fixture::duplicate_owner());
    let (_folder, archive) = blueprint_query_archive::open(&database, DcbOrigin::Encrypted, true)?;
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let session = CatalogQuerySession::open(&archive, languages, None)?;
    let selection = CatalogRecordSelection::Guid(common::guid(fixture::OWNER).parse()?);
    session.with_localized_queries(None, |parsed| -> TestResult {
        parsed.with_blueprints(selection, None, |checked| -> TestResult {
            parsed
                .values_only()
                .with_blueprints(selection, None, |values| {
                    compare_blueprints(&checked, &values)
                })?
        })?
    })
}

fn compare_blueprints(checked: &BlueprintSnapshot<'_>, values: &BlueprintValues<'_>) -> TestResult {
    assert_eq!(
        values.definitions.len(),
        2,
        "both physical GUID aliases survive"
    );
    assert_eq!(values.tiers.len(), 4, "two tiers per physical owner");
    compare_metadata(checked, values);
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "blueprint status"
    );
    assert_eq!(
        checked.requested_languages(),
        values.requested_languages,
        "locale request"
    );
    assert_eq!(
        checked.available_languages(),
        values.available_languages,
        "available locale"
    );
    assert_eq!(
        checked.localization_notes(),
        values.localization_notes,
        "localization diagnostics"
    );
    check_selection(checked.coverage(), &values.selection);
    check_selection(
        checked.dependency_coverage().globals(),
        &values.dependencies.globals,
    );
    check_selection(
        checked.dependency_coverage().dismantle(),
        &values.dependencies.dismantle,
    );
    check_selection(
        checked.dependency_coverage().categories(),
        &values.dependencies.categories,
    );
    sdk_marker_values::check(checked.definitions(), &values.definitions)?;
    sdk_marker_values::check(checked.tiers(), &values.tiers)?;
    sdk_marker_values::check(checked.presentations(), &values.presentations)?;
    sdk_marker_values::check(checked.game_texts(), &values.game_texts)?;
    sdk_marker_values::check(checked.public_names(), &values.public_names)?;
    for presentation in &values.presentations {
        let name = presentation.name().value().ok_or("protected recipe name")?;
        assert!(
            values.game_text(name).is_some(),
            "text resolves within this query"
        );
    }
    Ok(())
}

fn compare_metadata(checked: &BlueprintSnapshot<'_>, values: &BlueprintValues<'_>) {
    assert_eq!(checked.build(), values.build.as_ref(), "archive build");
    assert!(
        matches!(
            (checked.availability(), values.availability),
            (
                DatasetAvailability::Available,
                DatasetAvailability::Available
            )
        ),
        "selected owners are available"
    );
    let ranges = checked.unsupported_ranges();
    assert_eq!(
        ranges.len(),
        values.unsupported_ranges.len(),
        "range owners"
    );
    for (expected, actual) in ranges.iter().zip(&values.unsupported_ranges) {
        assert_eq!(
            expected.blueprint().input_ref(),
            actual.blueprint().input_ref(),
            "physical input"
        );
        assert_eq!(
            expected.blueprint().record_index(),
            actual.blueprint().record_index(),
            "owner index"
        );
        assert_eq!(
            expected.source_types(),
            actual.source_types(),
            "original types and ordering"
        );
    }
}

#[test]
fn unsupported_range_types_keep_their_owner_and_repeated_occurrences() -> TestResult {
    let (_folder, archive) = common::open(&detail::unknown_ranges_database(), DcbOrigin::Plain)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let selected = CatalogRecordSelection::Guid(common::guid(detail::UNKNOWN_RANGES).parse()?);
    parsed.with_blueprints(selected, None, |checked| -> TestResult {
        let [owner] = checked.unsupported_ranges() else {
            return Err("expected one owner with unsupported ranges".into());
        };
        let [first, second, third] = owner.source_types() else {
            return Err("expected three authored range occurrences".into());
        };
        assert_eq!(first, third, "repeated original type");
        assert_ne!(first, second, "two distinct types");
        parsed
            .values_only()
            .with_blueprints(selected, None, |values| {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "blueprint status"
                );
                compare_metadata(&checked, &values);
            })?;
        Ok(())
    })?
}

#[test]
fn empty_values_skip_locked_locales_and_callback_cancellation_is_fatal() -> TestResult {
    let (_folder, archive) =
        blueprint_query_archive::open(&fixture::database(), DcbOrigin::Plain, false)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let unread = archive.key_demand().snapshot().unread();
    let empty = CatalogRecordSelection::RecordIndex(u32::MAX);
    let cancel = CancelToken::new();
    let result = parsed
        .values_only()
        .with_blueprints(empty, Some(&cancel), |values| {
            assert!(values.definitions.is_empty(), "absent physical index");
            assert!(
                values.available_languages.is_empty(),
                "no locale payload requested"
            );
            cancel.cancel();
        });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    assert_eq!(
        unread,
        archive.key_demand().snapshot().unread(),
        "locked locale stays unopened"
    );
    Ok(())
}
