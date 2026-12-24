// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::DeclaredEquipment;
use p4kx_export::catalog_queries::{CatalogQuerySession, CatalogRecordSelection, ValuesOnly};
use p4kx_extraction::{CancelToken, EvidenceStatus};

use super::{DcbOrigin, LANGUAGES, TestResult, database, fixture};

use crate::sdk_marker_values as markers;

#[test]
fn values_preserve_declared_equipment_and_both_physical_owners() -> TestResult {
    let (_directory, archive) = fixture::open(&database(), DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let view = parsed.values_only();
    let mut owners = Vec::new();
    let summary =
        view.visit_declared_equipment(CatalogRecordSelection::All, None, |values| -> TestResult {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "explicit mode"
            );
            let [row] = values.rows.as_slice() else {
                return Err("expected one physical owner".into());
            };
            let index = *row
                .source()
                .record_index()
                .value()
                .ok_or("physical owner")?;
            owners.push(index);
            let selection = CatalogRecordSelection::RecordIndex(index);
            let checked =
                parsed.visit_declared_equipment(selection, None, |snapshot| -> TestResult {
                    let [owner] = snapshot.rows() else {
                        return Err("expected matching checked owner".into());
                    };
                    assert_eq!(owner.kind(), row.kind(), "record kind");
                    markers::check(&[owner.source()], &[row.source()])?;
                    markers::check(owner.port_containers(), row.port_containers())?;
                    markers::check(owner.attachments(), row.attachments())
                })?;
            assert_eq!(checked.owner_count(), 1, "one matching owner");
            compare_single_views(&view, row, index)?;
            Ok(())
        })?;
    assert_eq!(
        owners,
        [0, 1, 2],
        "aliases and empty declarations in physical order"
    );
    assert_eq!(
        (summary.owner_count, summary.row_count),
        (3, 3),
        "physical totals"
    );
    assert_eq!(summary.selection.unreadable_bodies, [3], "failed source");
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "unassessed summary"
    );
    Ok(())
}

#[test]
fn owner_value_visits_stop_at_the_first_callback_error_and_cancellation() -> TestResult {
    let (_directory, archive) = fixture::open(&database(), DcbOrigin::Plain)?;
    let session = CatalogQuerySession::open(&archive, LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let view = parsed.values_only();
    let all = CatalogRecordSelection::All;
    let mut calls = Vec::new();
    let failed = view.visit_item_bounds(all, None, |index, _| {
        calls.push(index);
        Err(CatalogError::Cancelled)
    });
    assert!(
        matches!(failed, Err(CatalogError::Cancelled)),
        "callback error"
    );
    assert_eq!(calls, [0], "no later callbacks");
    let cancel = CancelToken::new();
    let mut visited = 0;
    let stopped = view.visit_declared_equipment::<CatalogError>(all, Some(&cancel), |_| {
        visited += 1;
        cancel.cancel();
        Ok(())
    });
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "late cancellation"
    );
    assert_eq!(visited, 1, "one owner delivered");
    let retry = parsed.visit_declared_equipment::<CatalogError>(all, None, |_| Ok(()))?;
    assert_eq!(retry.owner_count(), 3, "independent checked request");
    Ok(())
}

fn compare_single_views(
    view: &ValuesOnly<'_, '_>,
    row: &DeclaredEquipment<'_>,
    index: u32,
) -> TestResult {
    let selection = CatalogRecordSelection::RecordIndex(index);
    let ports = view.visit_item_ports(selection, None, |i, p| -> TestResult {
        assert_eq!(i, index, "port owner");
        assert_eq!(
            serde_json::to_value(&p.rows)?,
            serde_json::to_value(row.port_containers())?,
            "ports"
        );
        Ok(())
    })?;
    assert_eq!(ports.row_count, row.port_containers().len(), "port count");
    let attachments = view.visit_attachment_constraints(selection, None, |i, a| -> TestResult {
        assert_eq!(i, index, "attachment owner");
        assert_eq!(
            serde_json::to_value(&a.rows)?,
            serde_json::to_value(row.attachments())?,
            "attachments"
        );
        Ok(())
    })?;
    assert_eq!(
        attachments.row_count,
        row.attachments().len(),
        "attachment count"
    );
    Ok(())
}
