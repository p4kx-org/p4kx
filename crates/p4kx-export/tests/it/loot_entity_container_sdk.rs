// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_export::build_catalog_from;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::loot::{
    LootDocumentQuery, LootDocumentReachability, LootDocumentSelection, read_loot_documents,
};
use p4kx_extraction::{Archive, EntryIssue, OpenOptions};
use p4kx_testkit::{TestContainer, TestEntry};
use serde_json::{Value, json};

use super::{
    ENTITY_DOCUMENT, ROOT, TARGET, assertions, source, source_documents,
    source_documents_and_targets,
};
use crate::health_origin_assertions as proof;
use crate::health_origin_entry_source as entries;
use crate::health_origin_fixture::{self as fixture, Fixture, TestResult};
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[test]
fn sdk_selects_physical_loot_document_aliases_from_the_same_catalog_scope() -> TestResult {
    let source = source_documents([
        TestEntry::stored(
            ENTITY_DOCUMENT,
            format!(r#"<Entity objectContainer="{TARGET}"/>"#),
        ),
        TestEntry::stored(
            ENTITY_DOCUMENT,
            format!(r#"<Entity objectContainer="{TARGET}"/>"#),
        ),
    ])?;
    let published = build_catalog_from(
        &source.archive,
        &source.entry,
        fixture::options().with_full_provenance(),
    )?;
    let catalog: Value = serde_json::from_slice(published.json())?;
    let expected = proof::rows(&catalog, "/declarations/lootEntityContainerDocuments/rows")?;
    proof::closure(&catalog)?;
    verify_original_aliases(&catalog, expected)?;
    let mut marker_rows = Value::Array(expected.to_vec());
    project_full_value(&mut marker_rows)?;
    let all = read_loot_documents(
        &source.archive,
        LootDocumentQuery::new(LootDocumentSelection::All),
        None,
    )?;
    assert_marker_inventory(&all.source_inventory);
    assert!(matches!(all.availability, DatasetAvailability::Available));
    assert_eq!(
        serde_json::to_value(&all.rows)?,
        marker_rows,
        "whole selected document table matches the Catalog"
    );
    let [first, alias] = all.rows.as_slice() else {
        return Err("both original physical document aliases".into());
    };
    let outer = first
        .containing_container()
        .value()
        .ok_or("original physical parent")?
        .entry_index();
    let inner = alias
        .document()
        .value()
        .ok_or("original physical alias")?
        .entry_index();
    assert_ne!(
        first.document().value(),
        alias.document().value(),
        "identical entry names retain different physical identities"
    );
    verify_exact_alias(&source.archive, outer, inner, &expected[1])
}

fn verify_original_aliases(catalog: &Value, aliases: &[Value]) -> TestResult {
    for alias in aliases {
        assertions::verify_physical(
            catalog,
            proof::cell(alias, "document", "present")?,
            ENTITY_DOCUMENT,
        )?;
        let link = proof::at(alias, "/links/value/0")?;
        assertions::verify_link(catalog, link)?;
        let attribute = proof::at(link, "/declaredPath")?;
        let document = proof::at(alias, "/document/value/inputRef")?;
        assert!(
            proof::uses(catalog, attribute)?.iter().any(|used| {
                used.get("source") == Some(document) && used.get("role") == Some(&json!("payload"))
            }),
            "the original payload use belongs to this physical alias"
        );
    }
    Ok(())
}

fn verify_exact_alias(archive: &Archive, outer: u32, inner: u32, expected: &Value) -> TestResult {
    let selection = LootDocumentSelection::Document {
        container_entry_index: outer,
        document_entry_index: inner,
    };
    let selected = read_loot_documents(archive, LootDocumentQuery::new(selection), None)?;
    assert_marker_inventory(&selected.source_inventory);
    assert_eq!(
        selected.coverage.reachability,
        LootDocumentReachability::Reached,
        "the selected alias retains its observed route"
    );
    assert!(
        selected.coverage.documents_complete,
        "the selected physical alias is fully observed"
    );
    assert_eq!(
        selected.coverage.visited_loot_containers, 1,
        "an admitted seed needs no other Loot bodies"
    );
    let mut marker_row = expected.clone();
    project_full_value(&mut marker_row)?;
    assert_eq!(
        serde_json::to_value(&selected.rows)?,
        json!([marker_row]),
        "the physical owner and its markers survive exact selection"
    );
    let selected = selected.rows.first().ok_or("one exact document")?;
    let link = selected
        .links()
        .value()
        .and_then(|links| links.first())
        .ok_or("original selector")?;
    assert_eq!(
        link.declared_path().origin().contains_encrypted_source(),
        Some(true),
        "the original encrypted entity member remains attributable"
    );
    Ok(())
}

#[test]
fn sdk_keeps_unreachable_physical_owners_distinct_from_unknown_reachability() -> TestResult {
    const UNREACHED: &str = "Data/ObjectContainers/PU/synthetic/unreached.socpak";
    for unknown in [false, true] {
        let source = source_documents_and_targets(
            unknown.then(|| TestEntry::stored(ENTITY_DOCUMENT, b"broken XML")),
            [TestEntry::stored(UNREACHED, TestContainer::new().build())],
        )?;
        let candidate = source
            .archive
            .entries()
            .iter()
            .find(|entry| entry.path() == UNREACHED)
            .ok_or("unreached fixture owner")?;
        let selection = LootDocumentSelection::Container {
            container_entry_index: u32::try_from(candidate.index())?,
        };
        let queried =
            read_loot_documents(&source.archive, LootDocumentQuery::new(selection), None)?;
        assert_marker_inventory(&queried.source_inventory);
        assert!(
            queried.rows.is_empty(),
            "mere physical presence cannot admit a document"
        );
        if unknown {
            assert_eq!(
                queried.coverage.reachability,
                LootDocumentReachability::Unavailable
            );
            assert!(matches!(
                queried.availability,
                DatasetAvailability::Unavailable
            ));
        } else {
            assert_eq!(
                queried.coverage.reachability,
                LootDocumentReachability::NotReached
            );
            assert!(matches!(queried.availability, DatasetAvailability::Absent));
        }
    }
    Ok(())
}

#[test]
fn sdk_missing_outer_entry_needs_an_intact_directory() -> TestResult {
    let source = entries::with_starmap(vec![TestEntry::stored(
        "Data/ObjectContainers/PU/synthetic/recovered.socpak",
        TestContainer::new().build(),
    )])?;
    let count = u32::try_from(source.archive.entries().len())?;
    let intact = read_loot_documents(
        &source.archive,
        LootDocumentQuery::new(LootDocumentSelection::Container {
            container_entry_index: count,
        }),
        None,
    )?;
    assert_marker_inventory(&intact.source_inventory);
    assert!(matches!(intact.availability, DatasetAvailability::Absent));
    assert!(intact.coverage.directory_complete && intact.coverage.documents_complete);
    assert_eq!(
        intact.coverage.reachability,
        LootDocumentReachability::NotReached
    );
    verify_recovered_missing_outer(source, count)
}

fn verify_recovered_missing_outer(source: Fixture, count: u32) -> TestResult {
    let Fixture {
        folder,
        archive,
        entry,
    } = source;
    drop((archive, entry));
    let path = folder.path().join("Data.p4k");
    let mut bytes = fs::read(&path)?;
    crate::export_health_recovery::remove_directory_record_and_end(&mut bytes)?;
    fs::write(&path, bytes)?;
    let archive = Archive::open_with(&path, OpenOptions::new().recover(true))?;
    let missing = count.checked_sub(1).ok_or("original removed ordinal")?;
    assert_eq!(
        archive.entries().len(),
        usize::try_from(missing)?,
        "the recovered inventory must omit the removed directory slot"
    );
    assert!(
        archive
            .issues()
            .iter()
            .any(|(_, issue)| matches!(issue, EntryIssue::Recovered)),
        "the source actually lost an original directory Entry"
    );
    let recovered = read_loot_documents(
        &archive,
        LootDocumentQuery::new(LootDocumentSelection::Container {
            container_entry_index: missing,
        }),
        None,
    )?;
    assert_marker_inventory(&recovered.source_inventory);
    assert!(recovered.rows.is_empty(), "the lost entry supplies no row");
    assert!(
        matches!(recovered.availability, DatasetAvailability::Unavailable),
        "a recovered directory cannot certify absence"
    );
    assert!(
        !recovered.coverage.directory_complete && !recovered.coverage.documents_complete,
        "a recovered entry count cannot certify directory or document completeness"
    );
    assert_eq!(
        recovered.coverage.reachability,
        LootDocumentReachability::Unavailable,
        "the reader cannot exclude the original ordinal"
    );
    Ok(())
}

#[test]
fn sdk_nested_ordinal_absence_keeps_the_actual_outer_payload_count() -> TestResult {
    let source = source(None)?;
    let outer = source
        .archive
        .entries()
        .iter()
        .find(|entry| entry.path() == ROOT)
        .ok_or("prepared outer container")?;
    let container = source.archive.open_container(outer)?;
    let count = u32::try_from(container.entries().len())?;
    let selected = read_loot_documents(
        &source.archive,
        LootDocumentQuery::new(LootDocumentSelection::Document {
            container_entry_index: u32::try_from(outer.index())?,
            document_entry_index: count,
        }),
        None,
    )?;
    assert_marker_inventory(&selected.source_inventory);
    assert_eq!(
        selected.coverage.reachability,
        LootDocumentReachability::Reached
    );
    assert!(selected.coverage.documents_complete);
    assert!(matches!(selected.availability, DatasetAvailability::Absent));
    Ok(())
}

#[test]
fn sdk_ineligible_nested_entry_keeps_its_original_path_selector() -> TestResult {
    const UNRELATED: &str = "unrelated.bin";
    let source = source_documents([TestEntry::stored(UNRELATED, b"fixture")])?;
    let outer = source
        .archive
        .entries()
        .iter()
        .find(|entry| entry.path() == ROOT)
        .ok_or("prepared outer container")?;
    let container = source.archive.open_container(outer)?;
    let inner = container
        .entries()
        .iter()
        .find(|entry| entry.path() == UNRELATED)
        .ok_or("exact member that does not qualify as EntXML")?;
    let selected = read_loot_documents(
        &source.archive,
        LootDocumentQuery::new(LootDocumentSelection::Document {
            container_entry_index: u32::try_from(outer.index())?,
            document_entry_index: u32::try_from(inner.index())?,
        }),
        None,
    )?;
    assert_marker_inventory(&selected.source_inventory);
    assert!(matches!(selected.availability, DatasetAvailability::Absent));
    assert!(selected.coverage.documents_complete);
    assert_eq!(
        selected.coverage.reachability,
        LootDocumentReachability::Reached
    );
    Ok(())
}
