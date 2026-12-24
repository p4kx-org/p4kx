// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus};
use serde_json::Value;

use super::{ALL, TestResult, fixture};

#[test]
fn values_preserve_physical_selection_and_all_serialized_fields() -> TestResult<()> {
    let (_folder, archive) = fixture::archive(true)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = forge.record(0).ok_or("physical owner")?.guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for selection in [
        ALL,
        CatalogRecordSelection::Guid(guid),
        CatalogRecordSelection::RecordIndex(1),
        CatalogRecordSelection::RecordIndex(fixture::UNREADABLE_HEADER),
        CatalogRecordSelection::RecordIndex(fixture::UNREADABLE_BODY),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        let expected = parsed.with_ifcs(selection, None, |checked| -> TestResult<_> {
            let mut rows = serde_json::to_value(checked.rows())?;
            let fields = replace_markers(&mut rows);
            assert_eq!(fields > 0, !checked.rows().is_empty(), "checked fields");
            Ok((
                rows,
                serde_json::to_value(checked.availability())?,
                checked.coverage().unreadable_headers.clone(),
                checked.coverage().unreadable_bodies.clone(),
            ))
        })??;
        parsed
            .values_only()
            .with_ifcs(selection, None, |values| -> TestResult<()> {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "explicit opt-in"
                );
                assert_eq!(
                    serde_json::to_value(values.rows)?,
                    expected.0,
                    "all fields for {selection:?}"
                );
                assert_eq!(
                    serde_json::to_value(values.availability)?,
                    expected.1,
                    "declaration"
                );
                assert_eq!(values.selection.unreadable_headers, expected.2, "headers");
                assert_eq!(values.selection.unreadable_bodies, expected.3, "bodies");
                Ok(())
            })??;
    }
    Ok(())
}

fn replace_markers(value: &mut Value) -> usize {
    match value {
        Value::Array(rows) => rows.iter_mut().map(replace_markers).sum(),
        Value::Object(fields) => {
            let found = fields.remove("containsEncryptedSource").is_some();
            if found {
                fields.insert("evidence".into(), Value::from("unassessed"));
            }
            usize::from(found) + fields.values_mut().map(replace_markers).sum::<usize>()
        }
        _ => 0,
    }
}

#[test]
fn component_opt_in_is_local_and_honors_cancellation() -> TestResult<()> {
    let (_folder, archive) = fixture::archive(false)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    values.with_flight_controllers(ALL, None, |result| -> TestResult<()> {
        let [first, second] = result.rows.as_slice() else {
            return Err("two physical controllers".into());
        };
        assert_eq!(
            first.owner().record_index().value(),
            Some(&0),
            "first owner"
        );
        assert_eq!(
            second.owner().record_index().value(),
            Some(&1),
            "alias owner"
        );
        assert_eq!(
            first.owner().guid().origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "physical key"
        );
        assert_eq!(
            first.interactions.disable_esp.origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "null field"
        );
        assert_eq!(
            first.interactions.enable_esp.origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "absent field"
        );
        super::values::controller_values(first)?;
        assert_eq!(
            first.settings.power_on_effect_tag.origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "resolved reference"
        );
        parsed.with_flight_controllers(ALL, None, |snapshot| {
            super::values::controllers(&snapshot)
        })??;
        Ok(())
    })??;
    let cancel = CancelToken::new();
    cancel.cancel();
    let stopped = values.with_thrusters(ALL, Some(&cancel), |_| ());
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "cancelled values read"
    );
    parsed.with_thrusters(ALL, None, |snapshot| super::values::thrusters(&snapshot))??;
    Ok(())
}
