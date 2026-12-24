// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::loot::{LootDocumentQuery, LootDocumentSelection};
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_testkit::TestEntry;

use super::{ALIAS_TARGET, ENTITY_DOCUMENT, source_documents};
use crate::health_origin_fixture::{Fixture, TestResult};
use crate::sdk_marker_values;

pub(super) fn check_repaired_targets(source: &Fixture) -> TestResult {
    let session = CatalogQuerySession::open(
        &source.archive,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let query = LootDocumentQuery::new(LootDocumentSelection::All);
    let all = parsed.values_only().read_loot_documents(query, None)?;
    let checked = parsed.read_loot_documents(query, None)?;
    sdk_marker_values::check(&checked.rows, &all.rows)?;
    let target = source
        .archive
        .entries()
        .iter()
        .find(|entry| entry.path() == ALIAS_TARGET)
        .ok_or("repaired physical target")?;
    let outer = u32::try_from(target.index())?;
    let nested = all
        .rows
        .iter()
        .find(|row| {
            row.containing_container()
                .value()
                .is_some_and(|entry| entry.entry_index() == outer)
        })
        .ok_or("reached nested document")?;
    let query = LootDocumentQuery::new(LootDocumentSelection::Document {
        container_entry_index: outer,
        document_entry_index: nested
            .document()
            .value()
            .ok_or("nested ordinal")?
            .entry_index(),
    });
    let selected = parsed.values_only().read_loot_documents(query, None)?;
    assert!(
        selected.reached_container,
        "the selector reached its physical target"
    );
    let checked = parsed.read_loot_documents(query, None)?;
    assert_eq!(checked.rows.len(), 1, "one selected nested document");
    sdk_marker_values::check(&checked.rows, &selected.rows)
}

#[test]
fn values_preserve_document_read_failures() -> TestResult {
    let source = source_documents([TestEntry::stored(ENTITY_DOCUMENT, b"broken XML")])?;
    let session = CatalogQuerySession::open(
        &source.archive,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let query = LootDocumentQuery::new(LootDocumentSelection::All);
    let values = parsed.values_only().read_loot_documents(query, None)?;
    assert!(
        !values.issues.failed_entries.is_empty(),
        "failed nested read"
    );
    let checked = parsed.read_loot_documents(query, None)?;
    sdk_marker_values::check(&checked.rows, &values.rows)
}
