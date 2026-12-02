// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, Record, SourceLocation, SourceUseRole, Value};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestType, TestValue};

use super::{ATTACHMENT, attachment, database, record_with_components};
use crate::build::original_input::test_support;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::equipment::paints::{PaintCompatibilityStatus, PaintSelection};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use crate::catalog_read::original::OriginalValuePart;
use crate::catalog_v3::catalog_item_components;
use crate::catalog_v3::catalog_item_components::selection::ItemSourceSelection;
use crate::record_observation::RecordObservation;
use crate::texts::TextSources;
use crate::{CatalogError, ExportAccountingError, Kind};

const ATTACHMENT_COMPONENT_INDEX: u32 = 2;
const PAINT_RECORD: u32 = 2;

#[test]
fn unreadable_component_prefix_prevents_a_positive_paint_match() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("paint-prefix.p4k");
    let out_of_bounds = [
        ATTACHMENT_COMPONENT_INDEX.to_le_bytes(),
        (u32::MAX - 1).to_le_bytes(),
    ]
    .concat();
    let owner = record_with_components(
        3,
        vec![
            TestValue::Raw(out_of_bounds),
            attachment(
                TestValue::text("Paints"),
                "Paint_First Child",
                "Required_First",
            ),
        ],
    );
    let bytes = database(TestType::Class(ATTACHMENT.to_owned()))
        .record(owner)
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", bytes))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let sources = TextSources::read_item_languages(&archive, &[])?;
    test_support::with_archive_projection(&archive, &sources, |forge, projection| {
        let record = forge
            .record(PAINT_RECORD)
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let prefix = check_canonical(&record, &projection.for_kind(Kind::Items))?;
        check_scoped(&archive, &prefix)
    })?;
    Ok(())
}

fn check_canonical<'source>(
    record: &Record<'source>,
    projection: &CatalogProjection<'_, 'source>,
) -> Result<SourceLocation, CatalogError> {
    let tree = record.tree().map_err(CatalogError::DataForge)?;
    let Some(Value::Array(components)) = tree.field("Components") else {
        return Err(ExportAccountingError::MissingFieldInspection.into());
    };
    let [prefix @ Value::Error(_), Value::Struct(_)] = components.as_ref() else {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    };
    let admission = RecordObservation::capture(projection.original(), record)?;
    let (_, _, location) = catalog_item_components::read(
        &tree,
        projection,
        &admission,
        None,
        |definition, originals, _| {
            let ordinal = ItemSourceSelection::read_attachment(&tree, originals)?;
            assert_eq!(
                ordinal.value(),
                Some(&1),
                "the known Paint is the second array member"
            );
            let (item, _) = crate::item::item(&tree, definition, originals, projection)?;
            assert_eq!(
                item.paint.item_type,
                Some("Paints"),
                "the decoded type should survive"
            );
            let origin = item
                .paint
                .original
                .ok_or(ExportAccountingError::MissingFieldInspection)?;
            assert!(
                !origin.source_set_complete(),
                "the prior unreadable member could affect selection"
            );
            Ok(originals.fact(prefix)?.location(OriginalValuePart::Value))
        },
    )?;
    Ok(location)
}

fn check_scoped(archive: &Archive, prefix: &SourceLocation) -> Result<(), CatalogError> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let selection = PaintSelection::RecordIndex(PAINT_RECORD);
    let scoped = parsed.read_paint_compatibility(selection, None)?;
    assert_eq!(
        scoped.status,
        PaintCompatibilityStatus::Unavailable,
        "the incomplete prefix cannot certify a match or absence"
    );
    assert!(
        scoped.row.is_none(),
        "the SDK must not publish a compatibility row"
    );
    assert_eq!(
        scoped.paint_records.incomplete_fields,
        [PAINT_RECORD],
        "the selected physical owner remains diagnosable"
    );
    assert!(
        !scoped.paint_inputs.source_set_complete(),
        "readable type evidence does not close the missing prefix"
    );
    assert_eq!(scoped.paint_inputs.contains_encrypted_source(), None);
    assert_eq!(scoped.source_inventory.source_count(), 0);
    assert_eq!(scoped.source_inventory.use_count(), 0);
    let original = parsed.paint_source_witness(selection)?;
    assert_eq!(scoped.status, original.status);
    assert_eq!(scoped.paint_records, original.paint_records);
    assert_eq!(scoped.paint_record_indices, original.paint_record_indices);
    let attempted = original
        .source_inventory
        .iter_uses()
        .find(|usage| usage.location() == prefix && usage.role() == SourceUseRole::Attempted)
        .ok_or(ExportAccountingError::MissingFieldInspection)?;
    assert!(
        !original
            .paint_inputs
            .source_uses_refs()
            .contains(attempted.id()),
        "the unreadable member is retained without claiming a contribution"
    );
    check_scoped_visit(&session)
}

fn check_scoped_visit(session: &CatalogQuerySession<'_>) -> Result<(), CatalogError> {
    let mut observed = Vec::new();
    let summary = session.visit_paint_compatibility(
        CatalogRecordSelection::RecordIndex(PAINT_RECORD),
        None,
        |row| {
            assert!(
                row.ship_record_indices().next().is_none(),
                "the fixture has no Ships"
            );
            observed.push(row.record_index());
            Ok::<(), CatalogError>(())
        },
    )?;
    assert_eq!(
        observed,
        [PAINT_RECORD],
        "the canonical Paint remains visible"
    );
    assert!(
        matches!(summary.availability, DatasetAvailability::Available),
        "the visit reports the known Paint",
    );
    assert!(
        !summary.is_complete(),
        "the visit must report the same incomplete prefix"
    );
    Ok(())
}
