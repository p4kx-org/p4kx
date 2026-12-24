// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::law::{LawFamily, LawRows, LawSnapshot, LawValueRows, LawValues};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceStatus, Language};
use serde::Serialize;

use super::super::record_values;
use super::TestResult;
use super::fixture::{self, FixtureMode};
use crate::sdk_marker_values;

#[test]
fn law_values_preserve_tables_text_domains_and_physical_aliases() -> TestResult {
    for mode in [FixtureMode::Canonical, FixtureMode::PhysicalAliases] {
        let (_folder, archive) = fixture::archive(mode)?;
        let entry = DataForgeEntry::read(&archive)?;
        let guid = entry.open()?.record(0).ok_or("infraction")?.guid();
        let languages = CatalogLanguageSelection::Selected(&[Language::French, Language::English]);
        let session = CatalogQuerySession::from_entry(&archive, &entry, languages, None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        for (family, selection) in [
            (LawFamily::All, all),
            (LawFamily::Infractions, CatalogRecordSelection::Guid(guid)),
            (
                LawFamily::InfractionSets,
                CatalogRecordSelection::RecordIndex(1),
            ),
            (
                LawFamily::Jurisdictions,
                CatalogRecordSelection::RecordIndex(0),
            ),
            (LawFamily::SecurityNetworkManifests, all),
            (
                LawFamily::All,
                CatalogRecordSelection::RecordIndex(u32::MAX),
            ),
        ] {
            parsed
                .values_only()
                .with_law(family, selection, None, |values| -> TestResult {
                    parsed.with_law(family, selection, None, |checked| {
                        compare(&checked, &values)
                    })?
                })??;
        }
        let cancel = CancelToken::new();
        let result = parsed
            .values_only()
            .with_law(LawFamily::All, all, Some(&cancel), |_| cancel.cancel());
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "callback cancellation must reach the caller"
        );
    }
    Ok(())
}

fn compare(checked: &LawSnapshot<'_>, values: &LawValues<'_>) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "source checks were skipped"
    );
    assert_eq!(values.build, checked.build, "Archive build");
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
    record_values::check_selection(&checked.coverage, &values.selection);
    sdk_marker_values::check(&checked.public_names, &values.public_names)?;
    sdk_marker_values::check(&checked.game_texts, &values.game_texts)?;
    family(checked.infractions.as_ref(), values.infractions.as_ref())?;
    family(
        checked.infraction_sets.as_ref(),
        values.infraction_sets.as_ref(),
    )?;
    family(
        checked.jurisdictions.as_ref(),
        values.jurisdictions.as_ref(),
    )?;
    family(
        checked.security_network_manifests.as_ref(),
        values.security_network_manifests.as_ref(),
    )
}

fn family(
    checked: Option<&LawRows<impl Serialize>>,
    values: Option<&LawValueRows<impl Serialize>>,
) -> TestResult {
    match (checked, values) {
        (None, None) => Ok(()),
        (Some(checked), Some(values)) => {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "source checks were skipped"
            );
            record_values::check_availability(checked.availability, values.availability)?;
            sdk_marker_values::check(&checked.rows, &values.rows)
        }
        _ => Err("law family selection changed".into()),
    }
}
