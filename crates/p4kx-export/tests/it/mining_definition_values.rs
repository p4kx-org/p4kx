// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::mining::MiningDefinitionSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, RecordValues,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus, SourceValueState};
use serde::Serialize;

use super::fixture;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

use crate::sdk_marker_values as markers;

pub(crate) fn check(
    checked: &MiningDefinitionSnapshot<'_, impl Serialize>,
    values: &RecordValues<'_, impl Serialize>,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    markers::check(checked.rows(), &values.rows)?;
    markers::check(checked.public_names(), &values.public_names)?;
    markers::check(checked.game_texts(), &values.game_texts)?;
    assert_eq!(values.build.as_ref(), checked.build(), "Archive build");
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability())?,
        "declaration availability"
    );
    assert_eq!(
        values.requested_languages,
        checked.requested_languages(),
        "requested locales"
    );
    assert_eq!(
        values.available_languages,
        checked.available_languages(),
        "opened locales"
    );
    assert_eq!(
        values.localization_notes,
        checked.localization_notes(),
        "locale diagnostics"
    );
    let physical = checked.coverage();
    assert_eq!(
        values.selection.unreadable_headers, physical.unreadable_headers,
        "headers"
    );
    assert_eq!(
        values.selection.unreadable_bodies, physical.unreadable_bodies,
        "bodies"
    );
    assert_eq!(
        values.selection.skipped_leftovers, physical.skipped_leftovers,
        "leftovers"
    );
    Ok(())
}

#[test]
fn entity_values_preserve_aliases_malformed_slots_and_radar_selection() -> TestResult {
    let alias = CatalogRecordSelection::Guid(common::guid(fixture::DUPLICATE).parse()?);
    for database in [
        fixture::database(),
        fixture::database().record(fixture::radar_global()),
    ] {
        let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        for selection in [
            CatalogRecordSelection::All,
            alias,
            CatalogRecordSelection::RecordIndex(1),
        ] {
            parsed.with_mineable_entities(selection, None, |checked| -> TestResult {
                parsed
                    .values_only()
                    .with_mineable_entities(selection, None, |values| check(&checked, &values))?
            })??;
        }
    }
    Ok(())
}

#[test]
fn an_unreadable_radar_record_leaves_the_owner_without_a_scan_signature() -> TestResult {
    let (_folder, archive) =
        common::open(&fixture::unreadable_radar_database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let owner = CatalogRecordSelection::RecordIndex(0);
    parsed.with_mineable_entities(owner, None, |checked| -> TestResult {
        assert_eq!(
            checked.dependency_coverage().unreadable_bodies,
            [8],
            "only the single radar dependency failed"
        );
        parsed
            .values_only()
            .with_mineable_entities(owner, None, |values| -> TestResult {
                check(&checked, &values)?;
                let [row] = values.rows.as_slice() else {
                    return Err("expected the selected mineable owner".into());
                };
                let base = row
                    .radar
                    .first()
                    .and_then(|radar| radar.properties.value())
                    .and_then(|properties| properties.base_signature_params.value())
                    .ok_or("authored radar properties")?;
                assert_eq!(
                    base.signatures.value().map(Vec::len),
                    Some(4),
                    "authored slots"
                );
                assert_eq!(
                    base.scan_signature.state(),
                    SourceValueState::Absent,
                    "unknown scan slot"
                );
                Ok(())
            })?
    })?
}

#[test]
fn cancellation_after_a_values_callback_preserves_the_checked_session() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::new();
    let owner = CatalogRecordSelection::RecordIndex(0);
    let result = parsed
        .values_only()
        .with_mineable_entities(owner, Some(&cancel), |values| {
            let scan = values
                .rows
                .first()
                .and_then(|row| row.radar.first())
                .and_then(|radar| radar.properties.value())
                .and_then(|properties| properties.base_signature_params.value())
                .map(|base| &base.scan_signature);
            assert_eq!(
                scan.and_then(|cell| cell.value()),
                Some(&4270.0),
                "selected radar slot"
            );
            assert_eq!(
                scan.map(|cell| cell.origin().evidence_mode()),
                Some(EvidenceMode::ValuesOnly),
                "scan origin"
            );
            cancel.cancel();
        });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "outer cancellation"
    );
    parsed.with_mineable_entities(owner, None, |checked| -> TestResult {
        let row = checked.rows().first().ok_or("checked owner")?;
        assert_eq!(
            row.source.guid().origin().contains_encrypted_source(),
            Some(true),
            "default marker"
        );
        Ok(())
    })??;
    Ok(())
}
