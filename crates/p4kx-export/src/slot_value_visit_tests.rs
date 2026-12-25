// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::EvidenceStatus;

use super::{CatalogError, Guid, LoadoutError, LoadoutOwnerKind, SlotValueSummary, Wanted};
use crate::guid_text::CatalogGuid;

#[test]
fn failed_roots_are_delivered_without_a_row_in_visit_order() -> Result<(), CatalogError> {
    let mut summary = SlotValueSummary {
        owner_count: 2,
        row_count: 0,
        selection: super::CatalogRecordCoverage::default(),
        missing_record_indices: Vec::new(),
        failed_roots: Vec::new(),
        owners_with_issues: 0,
        evidence: EvidenceStatus::Unassessed,
    };
    let error = LoadoutError::UnknownClass {
        name: "Missing".into(),
    };
    let mut delivered = Vec::new();
    for record_index in [9, 4] {
        let want = Wanted {
            record_index,
            guid: CatalogGuid(Guid::default()),
            kind: LoadoutOwnerKind::Ship,
        };
        summary.deliver(want, &Err(error.clone()), None, &mut |owner| {
            assert!(matches!(owner.evidence, EvidenceStatus::Unassessed));
            assert_eq!(owner.resolution_error, Some(&error));
            assert!(owner.slots.is_none());
            assert!(
                owner.observed_issues.is_none(),
                "failed root has no child assessment"
            );
            delivered.push(owner.record_index);
            Ok::<_, CatalogError>(())
        })?;
    }
    assert_eq!(delivered, [9, 4]);
    assert_eq!(summary.failed_roots, delivered);
    assert_eq!(summary.row_count, 0);
    assert_eq!(summary.owners_with_issues, 0, "root failures are separate");
    Ok(())
}
