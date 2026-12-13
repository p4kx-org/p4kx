// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::ProvenanceMode;
use serde_json::{Value, json};

use super::{RetainedOriginClosure, TestResult, verify_members};
use crate::catalog_capture::CatalogCapture;
use crate::real_archive_catalog_table_parity::{
    ComparedRows, Origins, Projection, RowSelection, ScopedTextProof,
};

#[test]
fn retained_marker_rows_and_members_verify_independent_full_origin_closure() -> TestResult {
    let source_list = json!([
        {"id":"entry","ancestors":["archive"]},
        {"id":"archive","ancestors":[]},
        {"id":"unrelated","ancestors":[]}
    ]);
    let use_list = json!([
        {"id":"use-rows","source":"entry"},
        {"id":"use-member","source":"archive"},
        {"id":"use-unrelated","source":"unrelated"}
    ]);
    assert_eq!(
        compare(&source_list, &use_list, true)?,
        (2, 2),
        "only the compared row and member Uses and their physical ancestors are counted"
    );
    for (sources, uses) in [
        (
            source_list.clone(),
            json!([{"id":"use-member","source":"archive"}]),
        ),
        (
            json!([{"id":"entry","ancestors":["missing"]}, {"id":"archive","ancestors":[]}]),
            use_list.clone(),
        ),
        (
            source_list.clone(),
            json!([
                {"id":"use-rows","source":"entry"},
                {"id":"use-rows","source":"entry"},
                {"id":"use-member","source":"archive"}
            ]),
        ),
    ] {
        assert!(
            compare(&sources, &uses, true).is_err(),
            "a missing or duplicated Use or physical ancestor fails the proof"
        );
    }
    assert!(
        compare(&source_list, &use_list, false).is_err(),
        "the member contributes its own exact encryption marker"
    );
    Ok(())
}

#[test]
fn retained_marker_text_proof_collects_only_selected_full_text_sources() -> TestResult {
    let identity = json!({"state":"present","value":"selected"});
    let marker = json!({
        "id": identity,
        "displayText": {"state":"present","value":"fixture","containsEncryptedSource":true}
    });
    let selected = json!({
        "id": identity,
        "displayText": {
            "state":"present","value":"fixture","containsEncryptedSource":true,
            "sourceSetComplete":true,"sourceUsesRefs":["selected-use"]
        }
    });
    let unrelated = json!({
        "id": {"state":"present","value":"unrelated"},
        "displayText": {"sourceUsesRefs":["unselected-use"]}
    });
    let mut texts = ScopedTextProof::default();
    texts.retain_markers(&[] as &[Value], &[marker])?;
    let origins = RetainedOriginClosure::default();
    let mut capture = CatalogCapture::default();
    texts.project_retained_markers(&mut capture, &origins);
    origins.project(&mut capture);
    let bytes = format!(
        r#"{{"texts":{{"gameTexts":[{unrelated},{selected}]}},"provenance":{{"sources":[{{"id":"locale","ancestors":[]}}],"uses":[{{"id":"selected-use","source":"locale"}}]}}}}"#
    );
    let observed = capture.read(bytes.as_bytes())?;
    texts.verify(&observed)?;
    assert_eq!(
        origins.counts(&observed)?,
        (1, 1),
        "only the selected text requires physical evidence"
    );
    Ok(())
}

#[test]
fn retained_marker_scope_preserves_independent_full_profile_inventory() -> TestResult {
    let source = json!({"id":"profile","ancestors":[],"path":"original-profile"});
    let payload_evidence = json!({"id":"profile-use","source":"profile","role":"payload"});
    let read = |physical, references| {
        let independent = Origins {
            uses: std::iter::once(("profile-use".to_owned(), payload_evidence.clone())).collect(),
            sources: std::iter::once(("profile".to_owned(), source.clone())).collect(),
        };
        let origins = RetainedOriginClosure::with_expected(independent);
        let mut capture = CatalogCapture::default();
        origins.project(&mut capture);
        let bytes = format!(r#"{{"provenance":{{"sources":{physical},"uses":{references}}}}}"#);
        origins.counts(&capture.read(bytes.as_bytes())?)
    };
    let sources = json!([&source]);
    let uses = json!([&payload_evidence]);
    assert_eq!(read(&sources, &uses)?, (1, 1));
    let wrong_source = json!([{"id":"profile","ancestors":[],"path":"changed"}]);
    assert!(
        read(&wrong_source, &uses)
            .is_err_and(|error| error.to_string().contains("physical source differs")),
        "physical Profile evidence remains exact"
    );
    let wrong_use = json!([{"id":"profile-use","source":"profile","role":"selector"}]);
    assert!(
        read(&sources, &wrong_use).is_err_and(|error| error.to_string().contains("use differs")),
        "Profile source roles remain exact"
    );
    Ok(())
}

#[test]
fn retained_facility_rows_close_physical_input_refs_without_source_uses() -> TestResult {
    let full = json!({
        "room": {"state":"present","value":7,"containsEncryptedSource":true,
                 "sourceSetComplete":true,"sourceUsesRefs":["room-use"]},
        "descriptor": {"inputRef":"room-descriptor","entryIndex":3}
    });
    let markers = json!({
        "room": {"state":"present","value":7,"containsEncryptedSource":true},
        "descriptor": {"inputRef":"room-descriptor","entryIndex":3}
    });
    let descriptor = json!({"id":"room-descriptor","ancestors":["ancestor"]});
    let ancestor = json!({"id":"ancestor","ancestors":[]});
    let forge = json!({"id":"forge","ancestors":[]});
    let read = |sources| {
        let origins = RetainedOriginClosure::with_inputs();
        let mut capture = CatalogCapture::default();
        origins.project_member(&mut capture, "/early");
        origins.project_member(&mut capture, "/row");
        origins.project(&mut capture);
        let early = full.get("room").ok_or("example early source value")?;
        let wire = format!(
            r#"{{"early":{early},"provenance":{{"sources":{sources},"uses":[{{"id":"room-use","source":"forge"}}]}},"row":{full}}}"#
        );
        let selected = capture.read(wire.as_bytes())?;
        verify_members(&selected, &[("/row", &markers)])?;
        origins.finish(&selected, || {
            let mut inventory = CatalogCapture::default();
            origins.project(&mut inventory);
            Ok(inventory.read(wire.as_bytes())?)
        })
    };
    assert_eq!(read(json!([forge, ancestor, descriptor]))?, (1, 3));
    for sources in [json!([forge, ancestor]), json!([forge, descriptor])] {
        assert!(
            read(sources).is_err(),
            "a descriptor or archive ancestor unresolved by source uses must fail"
        );
    }
    Ok(())
}

#[test]
fn retained_nonlocalized_table_rejects_late_localization_use() -> TestResult {
    let rows = [json!({"state":"present","value":7,"containsEncryptedSource":true})];
    let original = json!({
        "state":"present","value":7,"containsEncryptedSource":true,
        "sourceSetComplete":true,"sourceUsesRefs":["reused-use"]
    });
    let read = |location, constrained| {
        let origins = RetainedOriginClosure::default();
        let mut capture = CatalogCapture::default();
        for (path, nonlocalized) in [("/first", false), ("/last", constrained)] {
            capture.project(
                &format!("{path}/rows"),
                Projection::Rows(
                    ComparedRows::table(path, &rows, RowSelection::All)
                        .with_provenance_mode(ProvenanceMode::MarkersOnly)
                        .with_retained_origins(Some(&origins))
                        .with_nonlocalized_origins(nonlocalized),
                ),
            );
        }
        origins.project(&mut capture);
        let bytes = format!(
            r#"{{"first":{{"rows":[{original}]}},"provenance":{{"sources":[{{"id":"entry","ancestors":[]}}],"uses":[{{"id":"reused-use","source":"entry","location":{location}}}]}},"last":{{"rows":[{original}]}}}}"#
        );
        let observed = capture.read(bytes.as_bytes())?;
        origins.finish(&observed, || {
            let mut inventory = CatalogCapture::default();
            origins.project(&mut inventory);
            Ok(inventory.read(bytes.as_bytes())?)
        })
    };
    let ordinary = json!({"type":"dataForge","recordIndex":5,"field":"name"});
    let locale = json!({"type":"localizationLookup","language":"en","selector":"selector"});
    assert_eq!(
        read(&ordinary, true)?,
        (1, 1),
        "authored DataForge evidence is accepted"
    );
    assert_eq!(
        read(&locale, false)?,
        (1, 1),
        "unrestricted table evidence may use a locale"
    );
    assert!(
        read(&locale, true).is_err_and(|error| error.to_string().contains("nonlocalized row")),
        "a later constrained table rejects localization even if the use ID was already seen"
    );
    Ok(())
}

fn compare(sources: &Value, uses: &Value, member_marker: bool) -> TestResult<(usize, usize)> {
    let markers = [json!({"state":"present","value":7,"containsEncryptedSource":true})];
    let member = json!({"state":"present","value":8,"containsEncryptedSource":member_marker});
    let original = |value, id| {
        json!({
            "state": "present",
            "value": value,
            "containsEncryptedSource": true,
            "sourceSetComplete": true,
            "sourceUsesRefs": [id],
        })
    };
    let origins = RetainedOriginClosure::default();
    let mut capture = CatalogCapture::default();
    capture.project(
        "/rows",
        Projection::Rows(
            ComparedRows::bare_array("/rows", &markers, RowSelection::All)
                .with_provenance_mode(ProvenanceMode::MarkersOnly)
                .with_retained_origins(Some(&origins)),
        ),
    );
    origins.project_member(&mut capture, "/member");
    origins.project(&mut capture);
    let bytes = format!(
        r#"{{"rows":[{}],"member":{},"provenance":{{"sources":{sources},"uses":{uses}}}}}"#,
        original(7, "use-rows"),
        original(8, "use-member"),
    );
    let observed = capture.read(bytes.as_bytes())?;
    assert!(
        verify_members(&observed, &[("/missing", &member)]).is_err(),
        "an absent required member fails even when all row evidence resolves"
    );
    verify_members(&observed, &[("/member", &member)])?;
    origins.finish(&observed, || {
        Err("an already closed scope needs no replay".into())
    })
}
