// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::OpenOptions;
use std::io::Write;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{
    Archive, CancelToken, EvidenceStatus, Filter, InputScope, ProvenanceMode, SourceUseRole,
};
use p4kx_testkit::{TestEntry, test_key};
use serde_json::{Value, json};

use super::{
    ClientProfileSettingsReport, GENERAL, GENERAL_XML, TestResult, VR, archive, at, catalog,
    read_profile_report, read_profiles,
};
use crate::catalog_queries::ArchiveValuesOnly;
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::sdk_scope::{self, Activity};
use crate::catalog_read::original::EntryCapture;
use crate::{
    CatalogError, CatalogOptions, ClientProfileWriteOutcome, ProfileKind, ProfileState,
    build_catalog, read_client_profile_settings, read_client_profile_settings_for,
    write_client_profile_settings_with_origins,
};

const PROFILES: &str = "/configurations/clientProfileSettings";

fn full_profile(archive: &Archive, kind: ProfileKind) -> TestResult<ClientProfileSettingsReport> {
    Ok(read_profile_report(
        archive,
        |candidate| candidate == kind,
        ProvenanceMode::Full,
        None,
    )?)
}

#[test]
fn profile_evidence_matches_full_and_filtered_catalog_rows() -> TestResult {
    let (_directory, archive) = archive(
        vec![
            catalog::dataforge(),
            TestEntry::stored(GENERAL, GENERAL_XML),
            TestEntry::stored(VR, GENERAL_XML).encrypted(),
        ],
        Some(test_key()),
    )?;
    let filter = Filter::parse(VR)?;
    let complete = CatalogOptions::new(UNIX_EPOCH);
    let filtered = CatalogOptions {
        filter: Some(&filter),
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let full = read_profiles(&archive, ProvenanceMode::Full, None)?;
    let vr = full_profile(&archive, ProfileKind::VirtualReality)?;
    for (options, report) in [(&complete, &full), (&filtered, &vr)] {
        let built = build_catalog(&archive, options.with_full_provenance())?;
        let wire: Value = serde_json::from_slice(built.json())?;
        assert_eq!(
            &serde_json::to_value(report.settings())?,
            at(&wire, PROFILES)?,
            "values and immediate source uses match the canonical projection"
        );
    }

    let general = vr.settings().document(ProfileKind::General);
    assert_eq!(general.status().value(), Some(&ProfileState::Filtered));
    assert!(
        general.elements().is_empty(),
        "the sibling payload was excluded"
    );
    let document = vr.settings().document(ProfileKind::VirtualReality);
    assert_eq!(document.status().value(), Some(&ProfileState::Read));
    assert_eq!(document.requested_path(), VR);
    let [candidate] = document.candidates() else {
        return Err("one physical VR document candidate".into());
    };
    assert_eq!(
        candidate.source_path().value().map(String::as_str),
        Some(VR)
    );
    assert!(
        vr.provenance()
            .iter_uses()
            .any(|row| row.source() == candidate.input_ref() && row.scope() == InputScope::Payload),
        "the selected encrypted payload has scoped origin evidence"
    );
    Ok(())
}

#[test]
fn narrow_profile_query_retains_typed_values_without_opening_other_payloads() -> TestResult {
    let (_directory, archive) = archive(
        vec![
            TestEntry::stored(GENERAL, GENERAL_XML),
            TestEntry::stored(VR, "<Attributes/>").encrypted(),
        ],
        None,
    )?;
    let report = full_profile(&archive, ProfileKind::General)?;
    assert_eq!(
        report.build(),
        archive.build(),
        "read the Build from the Archive"
    );
    assert_eq!(report.settings().decoded_documents(), 1);
    assert!(!report.settings().has_failed_inputs());

    let general = report.settings().document(ProfileKind::General);
    let attribute = general.elements().get(1).ok_or("first Attr element")?;
    assert_eq!(attribute.parent().value(), Some(&Some(0)));
    assert_eq!(attribute.name().value().map(String::as_str), Some("Attr"));
    let declaration = attribute.declarations().get(1).ok_or("value declaration")?;
    let text = declaration.value();
    assert_eq!(text.value().value().map(String::as_str), Some(" 001&2 "));
    let lexeme = text.lexeme().ok_or("distinct authored spelling")?;
    assert!(lexeme.value().is_some_and(|value| value.contains("&amp;")));
    for id in text.value().origin().source_uses_refs() {
        assert!(
            report.provenance().iter_uses().any(|row| row.id() == id),
            "each direct source-use reference closes in the result"
        );
    }

    let sibling = report.settings().document(ProfileKind::VirtualReality);
    assert_eq!(sibling.status().value(), Some(&ProfileState::Filtered));
    let [candidate] = sibling.candidates() else {
        return Err("directory retained the unselected VR candidate".into());
    };
    assert!(
        !report.provenance().iter_uses().any(|row| {
            row.source() == candidate.input_ref()
                && (row.scope() == InputScope::Payload || row.role() == SourceUseRole::Attempted)
        }),
        "the encrypted unreadable sibling contributes only directory evidence"
    );
    Ok(())
}

#[test]
fn profile_queries_return_an_encrypted_value_without_proof_inventory() -> TestResult {
    let (_directory, archive) = archive(
        vec![TestEntry::stored(VR, GENERAL_XML).encrypted()],
        Some(test_key()),
    )?;
    let value_path = "/settings/documents/1/elements/1/declarations/1/value/value";
    for report in [
        read_client_profile_settings(&archive, None)?,
        read_client_profile_settings_for(&archive, ProfileKind::VirtualReality, None)?,
    ] {
        let encoded = serde_json::to_value(&report)?;
        assert_eq!(
            at(&encoded, value_path)?,
            &json!({"state": "present", "value": " 001&2 ", "containsEncryptedSource": true}),
            "both queries retain the authored value and encryption without proof references"
        );
        assert_eq!(
            at(&encoded, "/provenance")?,
            &json!({"sources": [], "uses": []}),
            "marker results retain no proof inventory"
        );
    }
    let mut output = Vec::new();
    let outcome = write_client_profile_settings_with_origins(&archive, None, &mut output)?;
    assert_eq!(outcome, ClientProfileWriteOutcome::Complete);
    let encoded: Value = serde_json::from_slice(&output)?;
    let field = at(&encoded, value_path)?;
    assert_eq!(
        (field.get("value"), field.get("containsEncryptedSource")),
        (Some(&json!(" 001&2 ")), Some(&json!(true))),
        "full provenance retains the same authored value and encryption"
    );
    assert_eq!(
        field.get("sourceSetComplete"),
        Some(&json!(true)),
        "the encrypted declaration has complete direct evidence"
    );
    let references = super::rows(field, "/sourceUsesRefs")?;
    let [reference] = references else {
        return Err("expected one source use for the original value".into());
    };
    let uses = super::rows(&encoded, "/provenance/uses")?;
    assert!(
        uses.iter().any(|used| {
            used.get("id") == Some(reference) && used.get("scope") == Some(&json!("payload"))
        }),
        "the writer resolves the original payload use in its own inventory"
    );
    Ok(())
}

#[test]
fn profile_values_match_text_and_binary_documents_without_observations() -> TestResult {
    let (_directory, archive) = archive(
        vec![
            TestEntry::stored(super::GENERAL_SOURCE, GENERAL_XML),
            TestEntry::stored(VR, super::cryxml::profile()).encrypted(),
        ],
        Some(test_key()),
    )?;
    let view = ArchiveValuesOnly::new(&archive);
    let before = EntryCapture::optional_observation_count();
    let both = view.read_client_profile_settings(None)?;
    let (vr, reads) = sdk_scope::observe(|| {
        view.read_client_profile_settings_for(ProfileKind::VirtualReality, None)
    })?;
    assert_eq!(reads, [Activity::ReadEntry(1)], "only the VR payload opens");
    assert_eq!(
        EntryCapture::optional_observation_count(),
        before,
        "no optional Entry observations"
    );
    assert_eq!(both.build.as_ref(), archive.build(), "original Build");
    assert_eq!(both.settings.decoded_documents(), 2, "text and CryXml");
    assert_eq!(vr.settings.decoded_documents(), 1, "selected profile");
    for values in [&both, &vr] {
        assert!(
            matches!(values.evidence, EvidenceStatus::Unassessed),
            "explicit opt-in"
        );
    }
    let all = read_client_profile_settings(&archive, None)?;
    let one = read_client_profile_settings_for(&archive, ProfileKind::VirtualReality, None)?;
    markers::check(all.settings().documents(), both.settings.documents())?;
    markers::check(one.settings().documents(), vr.settings.documents())?;
    assert!(
        EntryCapture::optional_observation_count() > before,
        "checked reads still record evidence"
    );
    Ok(())
}

#[test]
fn profile_values_keep_real_failures_separate_from_selection() -> TestResult {
    let (_folder, first) = archive(
        vec![
            TestEntry::stored(GENERAL, "<broken"),
            TestEntry::stored(VR, GENERAL_XML).encrypted(),
        ],
        None,
    )?;
    let (_other, second) = archive(
        vec![
            TestEntry::stored(GENERAL, GENERAL_XML),
            TestEntry::stored(super::GENERAL_SOURCE, GENERAL_XML),
        ],
        None,
    )?;
    for (input, expected) in [
        (&first, [ProfileState::Malformed, ProfileState::Unreadable]),
        (&second, [ProfileState::Ambiguous, ProfileState::Missing]),
    ] {
        let view = ArchiveValuesOnly::new(input);
        let all = view.read_client_profile_settings(None)?;
        let checked = read_client_profile_settings(input, None)?;
        markers::check(checked.settings().documents(), all.settings.documents())?;
        for (document, state) in all.settings.documents().iter().zip(expected) {
            assert_eq!(document.status().value(), Some(&state), "document outcome");
        }
        let one = view.read_client_profile_settings_for(ProfileKind::General, None)?;
        assert_eq!(
            one.settings
                .document(ProfileKind::VirtualReality)
                .status()
                .value(),
            Some(&ProfileState::Filtered),
            "unselected document keeps its own status"
        );
    }
    Ok(())
}

#[test]
fn recovered_profiles_retain_candidates_without_opening_payloads() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let mut bytes = p4kx_testkit::ArchiveBuilder::new()
        .entry(TestEntry::stored(GENERAL, GENERAL_XML))
        .entry(TestEntry::stored("unrelated.xml", "<other/>"))
        .build();
    crate::damaged_archive::remove_directory_record_and_end(&mut bytes)?;
    std::fs::write(&path, bytes)?;
    let options = p4kx_extraction::OpenOptions::new().recover(true);
    let input = Archive::open_with(&path, options)?;
    let view = ArchiveValuesOnly::new(&input);
    let (values, reads) = sdk_scope::observe(|| view.read_client_profile_settings(None))?;
    assert!(
        reads.is_empty(),
        "a recovered directory cannot authorize a profile read"
    );
    let checked = read_client_profile_settings(&input, None)?;
    markers::check(checked.settings().documents(), values.settings.documents())?;
    for (profile, count) in values.settings.documents().iter().zip([1, 0]) {
        assert_eq!(profile.candidates().len(), count, "physical candidates");
        assert_eq!(
            profile.status().value(),
            Some(&ProfileState::Unavailable),
            "uncertain directory"
        );
    }
    Ok(())
}

#[test]
fn scoped_profiles_reject_cancellation_and_stale_archive() -> TestResult {
    let (directory, archive) = archive(vec![TestEntry::stored(GENERAL, GENERAL_XML)], None)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        read_client_profile_settings_for(&archive, ProfileKind::General, Some(&cancel)),
        Err(CatalogError::Cancelled)
    ));
    let view = ArchiveValuesOnly::new(&archive);
    assert!(
        matches!(
            view.read_client_profile_settings_for(ProfileKind::General, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "opt-in checks cancellation"
    );
    let mut file = OpenOptions::new()
        .append(true)
        .open(directory.path().join("Data.p4k"))?;
    file.write_all(b"changed")?;
    drop(file);
    assert!(
        matches!(
            view.read_client_profile_settings(None),
            Err(CatalogError::ArchiveChanged(_))
        ),
        "opt-in requires the original Archive"
    );
    assert!(matches!(
        read_client_profile_settings_for(&archive, ProfileKind::General, None),
        Err(CatalogError::ArchiveChanged(_))
    ));
    Ok(())
}
