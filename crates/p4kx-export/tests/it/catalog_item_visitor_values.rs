// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{ItemDefinitionSelection, ItemVisitSummary};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, CancelToken, EvidenceMode, EvidenceStatus};
use p4kx_testkit::TestEntity;
use serde_json::Value;

use super::mounts;
use crate::catalog_facility_instance_fixture as fleet;
use crate::catalog_tags_fixture as tags;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::sdk_marker_values;
use crate::variants_fixture::item_rank;

pub(super) fn compare_items(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    checked: &[Value],
    summary: &ItemVisitSummary,
) -> TestResult {
    let mut rows = Vec::new();
    let values = parsed
        .values_only()
        .visit_items(selection, None, |index, row| -> TestResult {
            assert_eq!(
                row.source().source().record_index().value(),
                Some(&index),
                "physical index"
            );
            assert_eq!(
                row.variant_of().origin().evidence_mode(),
                EvidenceMode::ValuesOnly,
                "variant"
            );
            rows.push(serde_json::to_value(row)?);
            Ok(())
        })?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    assert_eq!(values.row_count, summary.row_count, "canonical row count");
    assert_eq!(
        values.localization_notes, summary.localization_notes,
        "English read notes"
    );
    sdk_marker_values::check(checked, &rows)
}

#[test]
fn mount_values_keep_raw_flags_nested_targets_and_failed_siblings() -> TestResult {
    let all = CatalogRecordSelection::All;
    let flags = "  $EdItAbLe   swaponly  ";
    let (_folder, archive) = common::open(&mounts::single_vehicle(flags), DcbOrigin::Encrypted)?;
    compare_mounts(&archive, all)?;
    let (_folder, archive) = common::open(&fleet::database(), DcbOrigin::Plain)?;
    compare_mounts(&archive, all)?;
    let (_folder, archive) = fleet::encrypted_xml_archive()?;
    compare_mounts(
        &archive,
        CatalogRecordSelection::Guid(common::guid(fleet::SEAT).parse()?),
    )?;
    compare_mounts(&archive, CatalogRecordSelection::RecordIndex(u32::MAX))?;
    let (_folder, archive) = common::open(&item_rank::database(), DcbOrigin::Unknown)?;
    compare_mounts(&archive, all)
}

#[test]
fn mount_values_report_failed_vehicle_roots_after_admission() -> TestResult {
    let broken = TestEntity::new(
        fleet::DOCKED,
        "FixtureUnreadable",
        "libs/foundry/records/entities/spaceships/fixture_unreadable.xml",
    )
    .vehicle("", "")
    .record()
    .with_instance_index(u16::MAX);
    let database = mounts::single_vehicle("Editable").record(broken);
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let result = parsed.values_only().visit_items_with_default_mounts(
        CatalogRecordSelection::RecordIndex(1),
        None,
        |_, row| -> TestResult {
            let placements = row
                .default_mount_editability()
                .value()
                .ok_or("surveyed seat")?;
            assert_eq!(
                placements.counts.editable, 1,
                "readable ship still contributes"
            );
            Ok(())
        },
    )?;
    assert_eq!(result.items.row_count, 1, "selected seat");
    assert_eq!(result.fleet.owner_count, 2, "both vehicle headers admitted");
    assert_eq!(result.fleet.row_count, 1, "only the readable root resolves");
    assert_eq!(result.fleet.failed_roots, [2], "unreadable ship instance");
    assert!(
        result.fleet.selection.unreadable_headers.is_empty()
            && result.fleet.selection.unreadable_bodies.is_empty(),
        "resolution failures are separate from physical admission"
    );
    Ok(())
}

fn compare_mounts(archive: &Archive, selection: CatalogRecordSelection) -> TestResult {
    let session = CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let mut actual = Vec::new();
    let values = parsed.values_only().visit_items_with_default_mounts(
        selection,
        None,
        |index, row| -> TestResult {
            assert_eq!(
                row.source().source().record_index().value(),
                Some(&index),
                "physical index"
            );
            actual.push(serde_json::to_value(row)?);
            Ok(())
        },
    )?;
    let mut expected = Vec::new();
    let checked =
        parsed.visit_items_with_default_mounts(selection, None, |_, row| -> TestResult {
            expected.push(serde_json::to_value(row)?);
            Ok(())
        })?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "mount evidence"
    );
    assert!(
        matches!(values.fleet.evidence, EvidenceStatus::Unassessed),
        "fleet evidence"
    );
    assert_eq!(
        values.items.row_count, checked.items.row_count,
        "selected Items"
    );
    assert_eq!(
        values.fleet.owner_count, checked.fleet.owner_count,
        "fleet owners"
    );
    assert_eq!(
        values.fleet.row_count, checked.fleet.row_count,
        "resolved vehicles"
    );
    assert_eq!(
        serde_json::to_value(values.mounts)?,
        serde_json::to_value(checked.mounts)?,
        "observed mounts and unresolved attachments"
    );
    sdk_marker_values::check(&expected, &actual)
}

#[test]
fn storage_values_keep_tag_paths_and_missing_selection_indices() -> TestResult {
    let (_folder, archive) = common::open(&tags::entities(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::Guid(
        tags::guid(tags::ITEM).parse()?,
    ));
    let mut expected = Vec::new();
    let checked = parsed.visit_item_storage(selection, None, |row| -> TestResult {
        expected.push(serde_json::to_value(row)?);
        Ok(())
    })?;
    let mut actual = Vec::new();
    let values = parsed.values_only();
    let result = values.visit_item_storage(selection, None, |row| -> TestResult {
        let mut paths = Vec::new();
        row.visit_tag_paths(None, |_, path| {
            paths.push(path.len());
            Ok::<_, CatalogError>(())
        })?;
        assert_eq!(paths, [2, 2, 1], "repeated paths and unlisted Tag root");
        actual.push(serde_json::to_value(row)?);
        Ok(())
    })?;
    assert_eq!(result.items.row_count, 1, "selected Item");
    assert_eq!(
        result.unresolved_tag_edges, checked.unresolved_tag_edges,
        "observed edges"
    );
    sdk_marker_values::check(&expected, &actual)?;
    let missing = values.visit_item_storage(
        ItemDefinitionSelection::RecordIndices(&[u32::MAX]),
        None,
        |_| Err(CatalogError::Cancelled),
    )?;
    assert_eq!(
        missing.items.missing_record_indices,
        [u32::MAX],
        "missing owner"
    );
    assert!(
        matches!(missing.evidence, EvidenceStatus::Unassessed),
        "empty result"
    );
    Ok(())
}

#[test]
fn item_value_visits_stop_on_callback_error_or_cancellation() -> TestResult {
    let (_folder, archive) = common::open(&fleet::database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let all = CatalogRecordSelection::All;
    let mut callbacks = 0;
    let result = values.visit_items(all, None, |_, _| -> TestResult {
        callbacks += 1;
        Err("visitor stopped".into())
    });
    assert!(
        matches!(result, Err(error) if error.to_string() == "visitor stopped"),
        "callback error"
    );
    assert_eq!(callbacks, 1, "no later Item callback");
    let cancel = CancelToken::new();
    let mut callbacks = 0;
    let result = values.visit_items_with_default_mounts(all, Some(&cancel), |_, _| {
        callbacks += 1;
        cancel.cancel();
        Ok::<_, CatalogError>(())
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "fleet cancellation"
    );
    assert_eq!(callbacks, 1, "no later mount callback");
    let result =
        values.visit_item_storage(ItemDefinitionSelection::Records(all), Some(&cancel), |_| {
            callbacks += 1;
            Ok::<_, CatalogError>(())
        });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "storage cancellation"
    );
    assert_eq!(callbacks, 1, "no storage callback");
    Ok(())
}
