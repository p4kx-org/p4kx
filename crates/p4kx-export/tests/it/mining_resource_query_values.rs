// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

use super::mining_resource_query_archive as archive_fixture;
use super::mining_resource_query_fixture as fixture;
use crate::catalog_mineable_sdk::values;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[test]
fn mining_values_keep_physical_elements_protected_labels_and_direct_memberships() -> TestResult {
    let database = fixture::database()
        .record(fixture::duplicate_element())
        .record(fixture::unexpected_resource_element());
    let (_folder, archive) = archive_fixture::open(&database, DcbOrigin::Encrypted, true)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let aliases = CatalogRecordSelection::Guid(common::guid(fixture::ELEMENT_ALPHA).parse()?);
    for selection in [all, aliases] {
        parsed.with_mineable_elements(selection, None, |checked| -> TestResult {
            parsed
                .values_only()
                .with_mineable_elements(selection, None, |batch| values::check(&checked, &batch))?
        })??;
    }
    parsed.with_mineable_compositions(all, None, |checked| -> TestResult {
        parsed
            .values_only()
            .with_mineable_compositions(all, None, |batch| {
                let [row] = batch.rows.as_slice() else {
                    return Err("selected composition".into());
                };
                let reference = row.deposit_name.value().ok_or("deposit label")?;
                let text = batch.game_text(reference).ok_or("local game text")?;
                assert_eq!(
                    text.key().value(),
                    Some(&fixture::DEPOSIT_KEY),
                    "protected deposit"
                );
                values::check(&checked, &batch)
            })?
    })??;
    for selection in [all, CatalogRecordSelection::RecordIndex(0), aliases] {
        parsed.with_resource_types(selection, None, |checked| -> TestResult {
            parsed
                .values_only()
                .with_resource_types(selection, None, |batch| {
                    if let Some(first) = batch.rows.first() {
                        let groups = first.group_guids().value().ok_or("resource memberships")?;
                        assert_eq!(groups.len(), 2, "repeated positions in one group collapse");
                        let reference = first.name().value().ok_or("public resource name")?;
                        assert!(
                            batch.public_name(reference).is_some(),
                            "query-local resource name"
                        );
                    }
                    values::check(&checked, &batch)
                })?
        })??;
    }
    Ok(())
}
