// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::super::super::project_full_value;
use super::{
    DocumentOrigins, LootDocumentDigests, LootDocumentProjection, OrderedRows, SOURCES, TABLE,
    TestResult, USES, fingerprint,
};
use crate::catalog_capture::CatalogCapture;

#[test]
fn loot_document_marker_fixture_matches_original_nested_xml_catalog() -> TestResult {
    use std::time::UNIX_EPOCH;

    use p4kx_export::catalog_queries::loot::{LootDocumentQuery, LootDocumentSelection};
    use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
    use p4kx_export::{CatalogOptions, build_catalog_from};
    use p4kx_extraction::DataForgeEntry;

    let (_folder, archive) = open_fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let query = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let snapshot = query
        .parsed(None)?
        .read_loot_documents(LootDocumentQuery::new(LootDocumentSelection::All), None)?;
    let evidence = LootDocumentDigests::retain(&snapshot)?;
    let full = build_catalog_from(
        &archive,
        &entry,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    )?;
    let origins = DocumentOrigins::default();
    let mut capture = CatalogCapture::default();
    capture.project(
        &format!("{TABLE}/rows"),
        LootDocumentProjection::Rows(evidence.rows, &origins),
    );
    capture.project(SOURCES, LootDocumentProjection::Sources(&origins));
    capture.project(USES, LootDocumentProjection::Uses(&origins));
    let retained = capture.read(full.json())?;
    assert_eq!(
        retained.pointer(&format!("{TABLE}/rows")),
        Some(&json!(1)),
        "one nested Loot document"
    );
    let (uses, sources) = DocumentOrigins::verified_counts(&retained, USES, SOURCES)?;
    assert!(
        uses > 0 && sources >= 2,
        "both actual Entry identities and XML uses close"
    );
    Ok(())
}

fn open_fixture() -> TestResult<(tempfile::TempDir, p4kx_extraction::Archive)> {
    use p4kx_extraction::Archive;
    use p4kx_testkit::{
        ArchiveBuilder, DataForgeBuilder, TestContainer, TestEntry, TestRecord, TestStruct,
    };

    const ROOT: &str = "Data/ObjectContainers/PU/system/synthetic/syntheticsystem.socpak";
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("loot-proof.p4k");
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("StarMapObject"))
        .record(TestRecord::new(
            0x5712,
            "StarMapObject",
            "StarMapObject.Health",
            "libs/foundry/records/starmap/pu/system/alpha/health.xml",
        ));
    let container = TestContainer::new()
        .entry(TestEntry::stored(
            "syntheticsystem.xml",
            br#"<ObjectContainer version="14"/>"#,
        ))
        .entry(TestEntry::stored(
            "entdata\\source.entxml",
            br#"<Entity objectContainer="Data/ObjectContainers/PU/synthetic/missing.socpak"/>"#,
        ));
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(ROOT, container.build()).encrypted())
        .entry(TestEntry::stored(
            "Data/Libs/CosmoTools/LayerRecovery/LayerBackups.xml",
            b"<LayerBackups/>",
        ))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok((folder, archive))
}

#[test]
fn loot_document_markers_keep_original_entry_and_attribute_proof() -> TestResult {
    let full = example();
    let mut row = full
        .pointer("/rows/0")
        .ok_or("one Full Loot document")?
        .clone();
    project_full_value(&mut row)?;
    let mut ordered = OrderedRows::in_wire_order();
    ordered.use_marker_projection()?;
    ordered.append_row(fingerprint(row)?)?;
    let expected = ordered.finish();
    let check = |input: &Value| -> TestResult<(usize, usize)> {
        let origins = DocumentOrigins::default();
        let mut capture = CatalogCapture::default();
        capture.project("/rows", LootDocumentProjection::Rows(expected, &origins));
        capture.project("/sources", LootDocumentProjection::Sources(&origins));
        capture.project("/uses", LootDocumentProjection::Uses(&origins));
        let bytes = serde_json::to_vec(input)?;
        let retained = capture.read(bytes.as_slice())?;
        DocumentOrigins::verified_counts(&retained, "/uses", "/sources")
    };
    assert_eq!(check(&full)?, (3, 2), "each original source and use closes");
    for (path, replacement, expected_error) in mutations() {
        let mut changed = full.clone();
        *changed.pointer_mut(path).ok_or("mutation target")? = replacement;
        let error = check(&changed).expect_err("the mutated Full witness must fail");
        assert!(
            error.to_string().contains(expected_error),
            "wrong failure at {path}: {error}"
        );
    }
    Ok(())
}

fn mutations() -> [(&'static str, Value, &'static str); 6] {
    [
        (
            "/sources/1/ancestors",
            json!([]),
            "does not match its physical Archive lineage",
        ),
        (
            "/uses/2/role",
            json!("conversion"),
            "lost its original objectContainer attribute",
        ),
        (
            "/uses/2/location/indices/0",
            json!("8"),
            "lost its original objectContainer attribute",
        ),
        (
            "/uses/2/location/indices/1",
            json!("9"),
            "lost its original objectContainer attribute",
        ),
        (
            "/uses/2/id",
            json!("outside-document"),
            "source-use reference is unresolved",
        ),
        (
            "/rows/0/links/value/0/declaredPath/value",
            json!("other.socpak"),
            "wire digests differ",
        ),
    ]
}

fn example() -> Value {
    let carrier = |value: Value, id: &str| {
        json!({
            "state": "present", "value": value, "containsEncryptedSource": false,
            "sourceUsesRefs": [id], "sourceSetComplete": true
        })
    };
    json!({
        "rows": [{
            "containingContainer": carrier(json!({"inputRef": "outer", "entryIndex": 21}), "outer-entry"),
            "document": carrier(json!({"inputRef": "nested", "entryIndex": 7}), "nested-entry"),
            "links": carrier(json!([{
                "declaredPath": carrier(json!("original.socpak"), "object-container"),
                "nodeIndex": carrier(json!(4), "object-container"),
                "attributeOrdinal": carrier(json!(1), "object-container"),
            }]), "object-container"),
        }],
        "sources": [
            {"id": "outer", "kind": "archiveEntry", "entryIndex": 21, "ancestors": []},
            {"id": "nested", "kind": "archiveEntry", "entryIndex": 7, "ancestors": ["outer"]},
        ],
        "uses": [
            {"id": "outer-entry", "source": "outer", "role": "selector"},
            {"id": "nested-entry", "source": "nested", "role": "selector"},
            {"id": "object-container", "source": "nested", "role": "payload", "scope": "payload",
                "location": {"type": "subresource", "namespace": "xml", "indices": ["4", "1"], "field": "@objectContainer"}},
        ],
    })
}
