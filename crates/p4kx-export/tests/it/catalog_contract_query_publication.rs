// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractKey,
    ContractSnapshot, ContractSummaries, ContractValues,
};
use p4kx_extraction::{Archive, DataForgeEntry, EvidenceMode, Language};
use p4kx_testkit::{ArchiveBuilder, GlobalIniBuilder, TestEntry};
use serde_json::Value;

#[path = "catalog_contract_publication_checks.rs"]
mod checks;
#[path = "catalog_contract_publication_fixture.rs"]
mod fixture;
#[path = "catalog_contract_option_origins.rs"]
mod option_origins;
#[path = "catalog_contract_publication_origins.rs"]
mod origins;

use crate::catalog_contracts::TestResult;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

use super::full_catalog;

#[test]
fn retained_outside_aliases_publish_all_property_and_npc_texts() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let english = fixture::TEXTS
        .into_iter()
        .fold(GlobalIniBuilder::new(), |builder, (key, value)| {
            builder.text(key, value)
        })
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            fixture::database().build(),
        ))
        .entry(TestEntry::stored(Language::English.global_ini_path(), english).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let positions: Vec<_> = entry
        .open()?
        .records()
        .filter(|record| matches!(record.type_name(), Ok("ContractGenerator")))
        .map(|record| record.index())
        .collect();
    let [outside, selected] = positions.as_slice() else {
        return Err("two physical Generator aliases".into());
    };
    let catalog = full_catalog(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_contracts(
        CatalogRecordSelection::RecordIndex(*selected),
        None,
        |snapshot| verify(&snapshot, &catalog, *outside, *selected),
    )??;
    let key = ContractKey::new(
        crate::commodity_v3_fixture::guid(fixture::SELECTED_CONTRACT).parse()?,
        None,
    );
    parsed.with_contract(key, None, |snapshot| {
        verify(&snapshot, &catalog, *outside, *selected)
    })??;
    parsed.values_only().with_contract(key, None, |snapshot| {
        verify_values(&snapshot, *outside, *selected)
    })??;
    parsed.with_contract_summary(key, None, |summary| verify_summary(&summary, *outside))?;
    Ok(())
}

fn verify_values(snapshot: &ContractValues<'_>, outside: u32, selected: u32) -> TestResult {
    let [row] = snapshot.rows.as_slice() else {
        return Err("the selected alias's distinct logical contract".into());
    };
    assert_eq!(
        row.base.source.record_index(),
        selected,
        "the selected owner"
    );
    assert!(
        snapshot
            .dependency_generators
            .iter()
            .any(|source| { source.header().record_index().value() == Some(&outside) }),
        "the outside alias remains available for the published properties"
    );
    assert_eq!(
        snapshot.game_texts.len(),
        fixture::TEXTS.len(),
        "the protected text table contains exactly the requested keys"
    );
    for (key, expected) in fixture::TEXTS {
        let text = snapshot
            .game_texts
            .iter()
            .find(|text| text.key().value().and_then(|key| key.strip_prefix('@')) == Some(key))
            .ok_or("the retained protected key")?;
        let english = text
            .translations()
            .value()
            .and_then(|languages| languages.get("en"))
            .ok_or("the requested encrypted locale")?;
        for form in [&english.source_text, &english.display_text] {
            assert_eq!(
                form.value().map(AsRef::as_ref),
                Some(expected),
                "translation for {key}"
            );
            assert_eq!(
                form.origin().evidence_mode(),
                EvidenceMode::ValuesOnly,
                "the translated value has no source assessment"
            );
        }
    }
    Ok(())
}

fn verify_summary(summary: &ContractSummaries<'_>, outside: u32) {
    assert_marker_inventory(&summary.source_inventory);
    assert_eq!(
        summary.rows.len(),
        1,
        "the compact projection preserves the selected contract"
    );
    assert_eq!(
        summary.coverage.dependencies.related_generators,
        [outside],
        "the outside alias remains part of the canonical compact query"
    );
    assert!(
        summary.game_texts.is_empty(),
        "the summary excludes texts exclusive to property and NPC tables"
    );
}

fn verify(
    snapshot: &ContractSnapshot<'_>,
    catalog: &Value,
    outside: u32,
    selected: u32,
) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let [row] = snapshot.rows.as_slice() else {
        return Err("the selected alias's distinct logical contract".into());
    };
    assert_eq!(
        row.base.guid.value().map(|guid| guid.get().to_string()),
        Some(crate::commodity_v3_fixture::guid(
            fixture::SELECTED_CONTRACT
        )),
        "the earlier alias retains a separate logical contract"
    );
    assert_eq!(
        row.base.source.record_index(),
        selected,
        "the logical row belongs to the selected source"
    );
    assert!(
        snapshot
            .dependency_generators
            .iter()
            .any(|source| source.header().record_index().value() == Some(&outside)),
        "the canonical alias is retained as an outside-root source dependency"
    );
    assert!(
        snapshot.coverage.projection_failures.is_empty(),
        "all compatible source projections succeeded"
    );
    assert!(
        snapshot.coverage.shadowed_candidates.is_empty(),
        "the selected logical contract has no duplicate"
    );
    assert_eq!(
        snapshot.available_languages,
        [Language::English],
        "the encrypted requested locale was decoded"
    );
    for guid in &row.base.property_set_guids {
        assert!(
            snapshot
                .mission_property_sets
                .iter()
                .any(|set| &set.guid == guid),
            "every selected property-set link resolves in this snapshot"
        );
    }
    checks::verify(snapshot)?;
    origins::verify(snapshot, catalog, outside, selected)
}
