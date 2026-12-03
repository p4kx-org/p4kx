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
    origins.counts(&observed)
}
