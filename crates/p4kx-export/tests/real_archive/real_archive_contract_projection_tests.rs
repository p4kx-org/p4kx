// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::{Archive, DataForgeEntry, Language};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::Value;

use super::{
    Kind, OwnerScope, PATHS, Proof, RetainedOriginClosure, Route, ScopedTextProof, Selection,
    StreamedRowPaths, TestResult, markers, query, retain,
};
use crate::catalog_capture::CatalogCapture;
use crate::real_archive_catalog_table_parity::{
    Projection, retained_origins::RetainedOriginProjection,
};

#[path = "../it/catalog_contract_query_probe_fixture.rs"]
mod fixture;

fn open(directory: &tempfile::TempDir) -> TestResult<Archive> {
    let path = directory.path().join("contracts.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::database(None)))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"shared=Shared title\nlater_name=Other title\n",
        ))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

fn replay(proof: &Proof, catalog: &Value) -> TestResult {
    let paths = StreamedRowPaths::Tables(PATHS);
    let states = [proof.availability; 2];
    let origins = RetainedOriginClosure::with_inputs();
    let mut capture = CatalogCapture::default();
    paths.project(&mut capture, &states, &proof.rows, |rows| {
        Projection::RetainedOrigins(RetainedOriginProjection::Rows(rows, &origins))
    })?;
    let pools = proof.pools.finish()?;
    pools.project(&mut capture, &origins);
    proof.texts.project_retained_markers(&mut capture, &origins);
    origins.project(&mut capture);
    let bytes = serde_json::to_vec(catalog)?;
    let observed = capture.read(bytes.as_slice())?;
    paths.verify(&observed, &states, &proof.rows)?;
    pools.verify(&observed)?;
    proof.texts.verify(&observed)?;
    let (uses, sources) = origins.finish(&observed, || {
        let mut inventory = CatalogCapture::default();
        origins.project(&mut inventory);
        Ok(inventory.read(bytes.as_slice())?)
    })?;
    assert!(
        uses > 0 && sources > 0,
        "both tables retain contributing original uses and sources"
    );
    Ok(())
}

fn document(archive: &Archive) -> TestResult<Value> {
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    Ok(serde_json::from_slice(
        build_catalog(archive, options.with_full_provenance())?.json(),
    )?)
}

#[test]
fn contract_projections_check_both_ordered_tables_and_text_joins() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(&directory)?;
    let proof = query(&archive, None)?;
    assert_eq!(proof.owners, 1, "one original Generator");
    assert_eq!(
        proof.rows.map(|row| row.count),
        [3, 3],
        "one title per physical occurrence"
    );
    assert_eq!(proof.text_count, 2, "shared text is joined once");
    let document = document(&archive)?;
    let full = document.get("catalog").unwrap_or(&document);
    replay(&proof, full)?;
    for path in PATHS {
        let mut changed = full.clone();
        changed
            .pointer_mut(&format!("{path}/rows"))
            .and_then(Value::as_array_mut)
            .ok_or("fixture rows")?
            .reverse();
        assert!(
            replay(&proof, &changed).is_err(),
            "reordering {path} must fail"
        );
    }
    let mut changed = full.clone();
    *changed
        .pointer_mut("/projections/missionTitles/rows/0/title/key/containsEncryptedSource")
        .ok_or("fixture title marker")? = Value::Bool(true);
    assert!(
        replay(&proof, &changed).is_err(),
        "title encryption markers must agree"
    );
    let mut changed = full.clone();
    *changed
        .pointer_mut("/provenance/uses")
        .ok_or("fixture source uses")? = Value::Array(Vec::new());
    assert!(
        replay(&proof, &changed).is_err(),
        "matching marker rows still need a closed Full inventory"
    );
    let mut changed = full.clone();
    *changed
        .pointer_mut("/texts/gameTexts")
        .ok_or("fixture text registry")? = Value::Array(Vec::new());
    assert!(
        replay(&proof, &changed).is_err(),
        "the Full registry must contain every joined text"
    );
    Ok(())
}

#[test]
fn cold_contract_sequences_match_the_checked_owner_slices() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(&directory)?;
    let proof = query(&archive, None)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let contracts = parsed.with_contracts(all, None, |mut snapshot| -> TestResult<_> {
        let markers = markers::contracts(&snapshot)?;
        snapshot.mission_titles.reverse();
        assert_ne!(
            markers,
            markers::contracts(&snapshot)?,
            "the title sequence includes physical order"
        );
        Ok(markers)
    })??;
    let templates = parsed
        .with_contract_template_context(all, None, |snapshot| markers::templates(&snapshot))??;
    let brokers =
        parsed.with_mission_broker_context(all, None, |snapshot| markers::brokers(&snapshot))??;
    for (route, markers, paths) in [
        (Route::PropertySets, contracts, 6),
        (Route::Templates, templates, 4),
        (Route::Brokers, brokers, 4),
    ] {
        assert_eq!(
            proof.markers.get(route.dataset()),
            Some(&markers),
            "the cold owner slice must reproduce the retained evidence"
        );
        let wire = serde_json::to_value(markers)?;
        assert_eq!(
            wire.as_object().map(serde_json::Map::len),
            Some(paths),
            "each owner reports every applicable path including empty pools"
        );
    }
    Ok(())
}

#[test]
fn exact_contract_and_owner_match_the_same_full_rows() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(&directory)?;
    let document = document(&archive)?;
    let full = document.get("catalog").unwrap_or(&document);
    let guid = full
        .pointer("/projections/contracts/rows/0/guid/value")
        .and_then(Value::as_str)
        .ok_or("fixture parent GUID")?;
    for selector in [String::from("record/0"), format!("key/{guid}")] {
        let selection = Selection::parse(&selector)?;
        let evidence = selection.read(&archive)?;
        assert_eq!(
            evidence.receipt(),
            selection.read(&archive)?.receipt(),
            "reopening the same selection must preserve the cold receipt"
        );
        replay(&query(&archive, Some(evidence))?, full)?;
    }
    let missing_child = Selection::parse(&format!("key/{guid}/{guid}"))?;
    assert!(
        missing_child.read(&archive).is_err(),
        "an absent child cannot match its parent"
    );
    Ok(())
}

#[test]
fn selected_contract_rejects_missing_joins_and_mispaired_titles() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(&directory)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let selection = Selection::Record(0);
    let wrong = session.with_contracts(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |mut snapshot| -> TestResult<_> {
            snapshot.mission_titles.swap(0, 1);
            let wrong = selection.observe(&snapshot)?;
            snapshot.mission_property_sets.clear();
            assert!(
                selection.observe(&snapshot).is_err(),
                "every selected property link must resolve"
            );
            Ok(wrong)
        },
    )??;
    assert!(
        query(&archive, Some(wrong)).is_err(),
        "the complete query must reject a different title for the same contract"
    );
    Ok(())
}

#[test]
fn contract_projections_reject_mispaired_sdk_occurrences_and_missing_joins() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open(&directory)?;
    let entry = DataForgeEntry::read(&archive)?;
    let original = OwnerScope::read(&entry.open()?, Kind::Contracts)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    session.with_contracts(
        CatalogRecordSelection::All,
        None,
        |mut snapshot| -> TestResult {
            let [first, second, ..] = snapshot.mission_titles.as_slice() else {
                return Err("missing fixture title pair".into());
            };
            assert_eq!(
                first.title.key.value(),
                second.title.key.value(),
                "fixture titles share one key"
            );
            assert!(
                !first.title.translations.is_empty(),
                "the shared title has a translation"
            );
            snapshot.mission_titles.swap(0, 1);
            assert!(
                super::check_occurrences(&snapshot).is_err(),
                "equal titles do not make physical occurrences interchangeable"
            );
            snapshot.mission_titles.swap(0, 1);
            let owner = snapshot.generators.pop().ok_or("fixture Generator")?;
            assert!(
                super::check_coverage(&original, &snapshot).is_err(),
                "a row count cannot substitute for complete physical owner coverage"
            );
            snapshot.generators.push(owner);
            snapshot.game_texts.clear();
            assert!(
                retain(&original, snapshot, ScopedTextProof::default()).is_err(),
                "every selected SDK text must resolve"
            );
            Ok(())
        },
    )??;
    Ok(())
}
