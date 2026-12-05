// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;
use serde_json::{Value, json};

use crate::real_archive_catalog_size::replay::bindings::Receipt;

use super::{
    ArenaRow, EncounterRow, HEALTH, MissionDisposition, MissionDispositionRows, MissionEvidence,
    OrderedRows, Projection, TestResult, fingerprint, retain, verify_health,
};

#[test]
fn mission_configuration_marker_digest_requires_closed_full_evidence() -> TestResult {
    use p4kx_extraction::{
        InputScope, ProvenanceMode, SourceInput, SourceLocation, SourceUseRole, SourceUses,
    };

    use crate::catalog_capture::CatalogCapture;

    let shape = EncounterRow::MissionArena;
    let input = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly)
        .observe(SourceInput::Unknown, InputScope::Payload)?;
    let used = input.at(
        SourceLocation::Subresource {
            namespace: "dataforgeRecordDeclarations".to_owned(),
            indices: vec![11],
            field: "$fields".to_owned(),
        },
        SourceUseRole::Selector,
    )?;
    let mut full = sample_arena(11, used.reference().as_str());
    full["inputRef"] = json!(input.source_ref());
    full["source"]["roots"][0]["containsEncryptedSource"] = Value::Null;
    full["source"]["roots"][0]["sourceSetComplete"] = json!(true);
    let mut marker = full.clone();
    crate::real_archive_catalog_table_parity::project_full_value(&mut marker)?;
    let mut rows = OrderedRows::with_encounter(shape);
    rows.use_marker_projection()?;
    retain(&mut rows, shape, &marker)?;
    let digest = rows.finish();
    let check = |uses: &[Value]| -> TestResult {
        let evidence = MissionEvidence::new(&input);
        let mut capture = CatalogCapture::default();
        capture.project(
            "/rows",
            Projection::MissionRows(evidence.rows(digest, shape)),
        );
        capture.project("/uses", Projection::MissionUses(evidence.uses()));
        let document = serde_json::to_vec(&json!({"rows": [&full], "uses": uses}))?;
        let retained = capture.read(document.as_slice())?;
        assert_eq!(retained["uses"], 1);
        Ok(())
    };
    let original = serde_json::to_value(used.description())?;
    check(std::slice::from_ref(&original))?;
    assert!(check(&[]).is_err());
    assert!(check(&[original.clone(), original.clone()]).is_err());
    let mut localized = original.clone();
    localized["location"]["type"] = json!("localizationLookup");
    assert!(check(&[localized]).is_err());
    let mut coordinate = original.clone();
    coordinate["location"]["indices"][0] = json!("12");
    assert!(check(&[coordinate]).is_err());
    let mut foreign = original;
    foreign["source"] = json!("foreign-input");
    assert!(check(&[foreign]).is_err());
    Ok(())
}

#[test]
fn mission_arena_digest_separates_alias_order_and_wire_changes() -> TestResult {
    use crate::catalog_capture::CatalogCapture;

    let first = sample_arena(11, "p1");
    let second = sample_arena(12, "p2");
    let mut ordered = OrderedRows::with_encounter(EncounterRow::MissionArena);
    for row in [&first, &second] {
        let (key, wire) = EncounterRow::MissionArena.project(row.clone())?;
        ordered.append_encounter_row(key, fingerprint(wire)?)?;
    }
    let mut capture = CatalogCapture::default();
    capture.project("/rows", Projection::StreamRows(ordered.finish()));
    let compare = |rows| -> TestResult {
        let bytes = serde_json::to_vec(&json!({"rows": rows}))?;
        capture.read(bytes.as_slice())?;
        Ok(())
    };
    compare([first.clone(), second.clone()])?;
    let Err(reordered) = compare([second, first.clone()]) else {
        return Err("same-GUID physical aliases must retain their order".into());
    };
    assert!(
        reordered.to_string().contains("encounter order differ"),
        "physical identity and order are diagnosed separately"
    );
    let Err(changed) = compare([first, sample_arena(12, "changed-use")]) else {
        return Err("an altered arena contribution must fail parity".into());
    };
    assert!(
        changed.to_string().contains("wire digests differ"),
        "a source change preserves the owner identity"
    );
    Ok(())
}

#[test]
fn mission_arena_digest_preserves_binary32_wire_projection() -> TestResult {
    use crate::catalog_capture::CatalogCapture;

    #[derive(Serialize)]
    struct Source {
        finite: f32,
    }
    let header = json!({
        "inputRef": "physical-input",
        "recordIndex": {"state": "present", "value": 11},
        "guid": {"state": "present", "value": "fixture-guid"},
    });
    let row = ArenaRow {
        header,
        source: &Source { finite: 0.1 },
    };
    let producer = format!(r#"{{"rows":[{}]}}"#, serde_json::to_string(&row)?);
    let mut ordered = OrderedRows::with_encounter(EncounterRow::MissionArena);
    retain(&mut ordered, EncounterRow::MissionArena, &row)?;
    let mut capture = CatalogCapture::default();
    capture.project("/rows", Projection::StreamRows(ordered.finish()));
    capture.read(producer.as_bytes())?;
    let widened_row = serde_json::to_value(&row)?;
    let widened = serde_json::to_vec(&json!({"rows": [widened_row]}))?;
    assert!(
        capture.read(widened.as_slice()).is_err(),
        "widening an original Single changes its serialized finite projection"
    );
    Ok(())
}

fn sample_arena(index: u32, use_id: &str) -> Value {
    json!({
        "inputRef": "physical-input",
        "recordIndex": {"state": "present", "value": index},
        "guid": {"state": "present", "value": "shared-guid"},
        "source": {"roots": [{"sourceUsesRefs": [use_id]}], "values": []},
        "unrelatedDefinitionField": true,
    })
}

#[test]
fn mission_dispositions_reject_a_changed_family_skip_count() -> TestResult {
    use crate::real_archive_catalog_table_parity::measurement;

    let mut capture = measurement::normal_capture();
    capture.project(
        HEALTH,
        Projection::MissionDispositions(MissionDispositionRows),
    );
    let document = mission_health_document();
    let bytes = serde_json::to_vec(&document)?;
    let catalog = capture.read(bytes.as_slice())?;
    let receipt = receipt_for_mission_health(&document)?;
    assert!(
        document
            .pointer("/exportHealth/kinds/1/sourceEntries")
            .is_some()
            && catalog
                .pointer("/exportHealth/kinds/0/sourceEntries")
                .is_none(),
        "the mission projection retains disposition fields from the full health row"
    );
    receipt.binding()?.check_catalog(&catalog)?;
    let templates = MissionDisposition {
        owners: 3,
        skipped: 0,
    };
    verify_health(
        &catalog,
        [
            templates,
            MissionDisposition {
                owners: 5,
                skipped: 2,
            },
        ],
    )?;
    assert!(
        verify_health(
            &catalog,
            [
                templates,
                MissionDisposition {
                    owners: 5,
                    skipped: 1
                }
            ]
        )
        .is_err(),
        "the correct total requires the correct original Broker skip count"
    );
    Ok(())
}

fn mission_health_document() -> Value {
    use crate::real_archive_catalog_size::replay::bindings::catalog_selection_names;

    let completeness = catalog_selection_names()
        .map(|kind| (kind.to_owned(), json!({"status": "complete"})))
        .collect::<serde_json::Map<String, Value>>();
    json!({
        "schemaVersion": p4kx_export::SCHEMA_VERSION,
        "source": {
            "channel": "LIVE",
            "build": {
                "branch": "fixture",
                "version": "0.0.0",
                "changeNumber": "1",
                "buildId": "fixture"
            },
            "archiveSize": 47,
            "archiveModified": "2026-11-12T07:12:02Z"
        },
        "completeness": completeness,
        "exportHealth": {
            "publicationMode": "normal",
            "status": "complete",
            "read": "complete",
            "projection": "complete",
            "kinds": [
                sample_health("pools", 2, 9),
                sample_health("contractTemplates", 3, 0),
                sample_health("missionBrokerEntries", 5, 2)
            ]
        }
    })
}

fn receipt_for_mission_health(document: &Value) -> TestResult<Receipt> {
    let original_build = document.pointer("/source/build").ok_or("fixture Build")?;
    let mut measured_build = original_build
        .as_object()
        .ok_or("fixture Build object")?
        .clone();
    measured_build.insert("channel".to_owned(), json!("LIVE"));
    let archive = json!({
        "manifestSha256": "a".repeat(64),
        "build": measured_build,
        "archiveBytes": 47,
        "archiveCreatedUtc": "2026-11-12T07:12:01Z",
        "archiveModifiedUtc": "2026-11-12T07:12:02Z"
    });
    Ok(serde_json::from_value(json!({
        "channel": "LIVE", "archiveBefore": archive, "archiveAfter": archive
    }))?)
}

fn sample_health(kind: &str, owners: usize, skipped: usize) -> Value {
    json!({
        "kind": kind,
        "sourceInventoryComplete": true,
        "writtenRows": owners,
        "intentionallySkippedRows": 0,
        "sourceEntries": {
            "selected": 0,
            "projected": 0,
            "intentionallySkipped": 0,
            "failedRequiredReads": 0,
            "failedProjections": 0,
        },
        "sourceRecords": {
            "selected": owners + skipped,
            "readSuccessful": owners,
            "projected": owners,
            "intentionallySkipped": skipped,
            "omittedAfterReadFailure": 0,
            "omittedAfterProjectionFailure": 0,
            "failedSelectionCandidates": 0,
        }
    })
}
