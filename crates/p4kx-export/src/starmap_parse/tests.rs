// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, EvidenceMode};
use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry};

use crate::catalog_read::original::{
    AuthoredEntryPath, EntryCapture, EntryXml, with_entry_capture, with_entry_values,
};
use crate::export_entry_ledger::EntryOperation;
use crate::export_ledger::SourceDisposition;
use crate::starmap_index::Index;
use crate::starmap_read::main_xml;
use crate::starmap_xml::Document;
use crate::{CatalogError, ExportAccountingError, Kind};

use super::{Body, DescriptorScope};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const ROOT: &str = r"Data\ObjectContainers\PU\system\t\tsystem.socpak";
const NEXT: &str = r"Data\ObjectContainers\PU\system\t\next.socpak";

fn container(path: &str, xml: &str) -> TestEntry {
    TestEntry::stored(
        path,
        TestContainer::new()
            .entry(TestEntry::stored("main.xml", xml))
            .build(),
    )
}

fn opened(
    entries: Vec<TestEntry>,
) -> Result<(tempfile::TempDir, Archive), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    entries
        .into_iter()
        .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
        .write_to(&path)?;
    Ok((folder, Archive::open(path)?))
}

#[test]
fn object_values_report_corrupt_roots_without_retaining_receipts() -> TestResult {
    let (_folder, archive) = opened(vec![TestEntry::stored(ROOT, b"broken")])?;
    let index = Index::new(&archive);
    let read = with_entry_values(&archive, |capture| {
        let limits = (None, DescriptorScope::ObjectValues);
        super::read_all_scoped(&archive, &index, &[0], None, limits, capture)
    })?;
    let [failed] = read.ledger.entries.as_slice() else {
        return Err("expected a single descriptor failure".into());
    };
    assert!(failed.disposition.failed(), "failure is retained");
    assert!(
        failed.receipt.is_none(),
        "failed reads retain no optional proof"
    );
    Ok(())
}

#[test]
fn placement_values_retain_only_failed_operations_without_receipts() -> TestResult {
    let descriptor = r#"<ObjectContainer><ChildObjectContainers>
        <Child pos="1,2,3" locationType="1" guid="00000000-0000-4000-8000-000000000001"/>
    </ChildObjectContainers></ObjectContainer>"#;
    let unrelated = r#"<Entity EntityCryGUID="00000000-0000-4000-8000-000000000002"/>"#;
    let outer = TestContainer::new()
        .entry(TestEntry::stored("tsystem.xml", descriptor))
        .entry(TestEntry::stored("entdata/unmatched.entxml", unrelated))
        .entry(TestEntry::stored("entdata/broken.entxml", "<broken"))
        .build();
    let (_folder, archive) = opened(vec![TestEntry::stored(ROOT, outer)])?;
    let index = Index::new(&archive);
    let read = |capture: &EntryCapture<'_>| {
        let scope = DescriptorScope::LocationPlacements(capture.source_uses().evidence_mode());
        super::read_all_scoped(&archive, &index, &[0], None, (None, scope), capture)
    };
    let checked = with_entry_capture(&archive, read)?;
    let values = with_entry_values(&archive, read)?;
    assert_eq!(values.ledger.entry_evidence, EvidenceMode::ValuesOnly);
    let [failed] = values.ledger.entries.as_slice() else {
        return Err("only a failed companion should be retained".into());
    };
    assert_eq!(failed.disposition, SourceDisposition::ProjectionFailed);
    assert_eq!(failed.container_entry_index, Some(2), "malformed XML");
    assert!(failed.receipt.is_none(), "no retained dependency receipt");
    assert!(
        checked.ledger.entries.iter().any(|entry| {
            entry.container_entry_index == Some(1)
                && entry.disposition == SourceDisposition::Projected
                && entry.receipt.is_some()
        }),
        "checked read retains the unmatched companion"
    );
    assert!(
        checked.ledger.entries.contains(failed),
        "same operation and diagnosis"
    );
    Ok(())
}

#[test]
fn a_valid_empty_source_can_be_read_with_a_zero_child_budget() -> TestResult {
    for text in [
        "<ObjectContainer/>",
        "<ObjectContainer><ChildObjectContainers/></ObjectContainer>",
    ] {
        let (_folder, archive) = opened(vec![container(ROOT, text)])?;
        let source = with_entry_capture(&archive, |capture| {
            super::read_all(
                &archive,
                &Index::new(&archive),
                &[0],
                None,
                Some(0),
                capture,
            )
        })?;
        assert!(
            source.ledger.incomplete_inventories.is_empty(),
            "absent or empty child lists do not hide sources"
        );
        let [outer, xml] = source.ledger.entries.as_slice() else {
            return Err("actual container and XML operations expected".into());
        };
        assert_eq!(
            outer.disposition,
            SourceDisposition::Projected,
            "container directory opened"
        );
        assert_eq!(
            xml.disposition,
            SourceDisposition::Projected,
            "no child list means no truncated children"
        );
        assert_eq!(
            xml.operation,
            EntryOperation::ContainerXml,
            "actual selected XML projection"
        );
        assert_eq!(
            xml.container_entry_index,
            Some(0),
            "actual nested Entry index"
        );
    }
    Ok(())
}

#[test]
fn readable_bytes_with_invalid_xml_are_a_projection_failure() -> TestResult {
    let (_folder, archive) = opened(vec![container(
        ROOT,
        "<ObjectContainer><broken></ObjectContainer>",
    )])?;
    let source = with_entry_capture(&archive, |capture| {
        super::read_all(
            &archive,
            &Index::new(&archive),
            &[0],
            None,
            Some(10),
            capture,
        )
    })?;
    assert!(
        matches!(source.bodies.get(&0), Some(Body::Unparsed)),
        "the parser rejected the source"
    );
    let [outer, xml] = source.ledger.entries.as_slice() else {
        return Err("outer and inner observations expected".into());
    };
    assert_eq!(
        outer.disposition,
        SourceDisposition::Projected,
        "opening the container succeeded"
    );
    assert_eq!(
        xml.disposition,
        SourceDisposition::ProjectionFailed,
        "bytes were read but the typed XML projection failed"
    );
    Ok(())
}

#[test]
fn a_truncated_projection_keeps_its_readable_children_and_its_failure() -> TestResult {
    let xml = r#"<ObjectContainer><ChildObjectContainers><Child pos="0,0,0"/><Child pos="1,0,0"/></ChildObjectContainers></ObjectContainer>"#;
    let (_folder, archive) = opened(vec![container(ROOT, xml)])?;
    let source = with_entry_capture(&archive, |capture| {
        super::read_all(
            &archive,
            &Index::new(&archive),
            &[0],
            None,
            Some(1),
            capture,
        )
    })?;
    let Some(Body::Parsed { root, .. }) = source.bodies.get(&0) else {
        return Err("readable partial tree expected".into());
    };
    assert_eq!(
        root.children.len(),
        1,
        "readable selected child remains present"
    );
    assert!(root.truncated, "the actual budget loss is retained");
    assert!(
        source
            .ledger
            .incomplete_inventories
            .contains(&Kind::StarmapObjects),
        "omitted children can hide additional source containers"
    );
    assert!(
        source
            .ledger
            .entries
            .iter()
            .any(|entry| entry.operation == EntryOperation::ContainerXml
                && entry.disposition == SourceDisposition::ProjectionFailed),
        "retaining data cannot certify completeness"
    );
    Ok(())
}

#[test]
fn a_reachable_container_records_an_actual_directory_read() -> TestResult {
    let xml = format!(
        r#"<ObjectContainer><ChildObjectContainers><Child pos="0,0,0" external="1" name="{NEXT}"/></ChildObjectContainers></ObjectContainer>"#
    );
    let (_folder, archive) = opened(vec![
        container(ROOT, &xml),
        container(NEXT, "<ObjectContainer/>"),
    ])?;
    let source = with_entry_capture(&archive, |capture| {
        super::read_all(
            &archive,
            &Index::new(&archive),
            &[0],
            None,
            Some(10),
            capture,
        )
    })?;
    assert!(
        matches!(source.bodies.get(&1), Some(Body::Parsed { .. })),
        "the reachable original target is read",
    );
    assert!(
        source.ledger.incomplete_inventories.is_empty(),
        "there is no incomplete source frontier",
    );
    let directory = source
        .ledger
        .entries
        .iter()
        .find(|entry| {
            entry.entry_index == Some(1) && entry.operation == EntryOperation::ContainerDirectory
        })
        .ok_or("original directory operation")?;
    assert_eq!(
        directory.disposition,
        SourceDisposition::Projected,
        "the reachable directory was actually observed",
    );
    assert_eq!(
        directory.container_entry_index, None,
        "the directory operation does not claim an inner source",
    );
    Ok(())
}

#[test]
fn a_missing_external_container_preserves_the_authored_path() -> TestResult {
    let xml = format!(
        r#"<ObjectContainer><ChildObjectContainers><Child pos="0,0,0" external="1" name="{NEXT}"/></ChildObjectContainers></ObjectContainer>"#
    );
    let (_folder, archive) = opened(vec![container(ROOT, &xml)])?;
    let source = with_entry_capture(&archive, |capture| {
        super::read_all(
            &archive,
            &Index::new(&archive),
            &[0],
            None,
            Some(10),
            capture,
        )
    })?;
    let missing = source
        .ledger
        .entries
        .iter()
        .find(|entry| entry.entry_index.is_none())
        .ok_or("missing configured source identity")?;
    assert_eq!(missing.path.as_str(), NEXT, "the declared path survives");
    assert_eq!(
        missing.disposition,
        SourceDisposition::VerifiedMissingReference,
        "a complete lookup proves that the declared target is absent"
    );
    assert!(!missing.disposition.read_succeeded());
    missing.original()?;
    Ok(())
}

#[test]
fn a_missing_external_uses_the_actual_case_insensitive_first_attribute() -> TestResult {
    let xml = format!(
        r#"<ObjectContainer><ChildObjectContainers><cHiLd pos="0,0,0" eXtErNaL="1" NaMe="{NEXT}" name="other.socpak"/></ChildObjectContainers></ObjectContainer>"#
    );
    let (_folder, archive) = opened(vec![container(ROOT, &xml)])?;
    let source = with_entry_capture(&archive, |capture| {
        super::read_all(
            &archive,
            &Index::new(&archive),
            &[0],
            None,
            Some(10),
            capture,
        )
    })?;
    let Some(Body::Parsed { root, .. }) = source.bodies.get(&0) else {
        return Err("actual parsed original Child".into());
    };
    let child = root
        .children
        .first()
        .ok_or("actual selected case-insensitive Child")?;
    assert_eq!(
        child.external.as_ref().map(AuthoredEntryPath::as_str),
        Some(NEXT),
        "the first original attribute supplies the resolved path and retained receipt"
    );
    let missing = source
        .ledger
        .entries
        .iter()
        .find(|entry| entry.entry_index.is_none())
        .ok_or("actual missing authored external operation")?;
    assert_eq!(
        missing.path.as_str(),
        NEXT,
        "the same complete original bytes reach the operation"
    );
    Ok(())
}

#[test]
fn an_xml_node_from_another_parse_cannot_supply_a_placement_receipt() -> TestResult {
    let xml = r#"<ObjectContainer pos="1,2,3"/>"#;
    let (_folder, archive) = opened(vec![container(ROOT, xml)])?;
    with_entry_capture(&archive, |capture| {
        let entry = archive
            .entries()
            .first()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let mut ledger = super::ExportLedger::default();
        let original = main_xml(&archive, entry, capture, &mut ledger)?
            .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        let original = EntryXml::parse(&original.bytes, capture)?
            .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        let other = Document::parse(xml.as_bytes())
            .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        assert!(
            original.attribute_source(original.root(), "pos").is_ok(),
            "the exact node from the admitted read supplies a receipt"
        );
        for error in [
            original.node_source(other.root()).err(),
            original.attribute_source(other.root(), "pos").err(),
        ] {
            assert!(
                matches!(
                    error,
                    Some(CatalogError::Accounting(
                        ExportAccountingError::ConflictingSourceDatum
                    ))
                ),
                "an equal-looking node from another parse has no original coordinates"
            );
        }
        Ok(())
    })?;
    Ok(())
}
