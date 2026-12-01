// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{PaintPort, PaintPortMatch, PaintTagIndex};
use p4kx_extraction::{
    Archive, DataForge, FieldOrigin, ProvenanceMode, SourceEvidenceError, SourceInventory,
    SourceLocation, TagTree,
};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::build::original_input::test_support::{TestResult, with_archive_input_with_mode};
use crate::catalog_v3::tag_catalog;
use crate::record_header_field::RecordHeaderField;

const OFFERED: &str = r"Leaf.\label";
const REQUIRED: &str = r"Wanted.\root";

#[test]
fn paint_ancestry_uses_selected_positions_in_both_provenance_modes() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        with_archive_input_with_mode(&archive, mode, |forge, input| {
            check_mode(forge, input, mode)
        })?;
    }
    Ok(())
}

fn check_mode(
    forge: &DataForge<'_>,
    input: &OriginalCatalogInput<'_, '_>,
    mode: ProvenanceMode,
) -> TestResult {
    let tags = tag_catalog::read_context(forge, input, None)?.context;
    let matched = matching_ancestry(tags.tree())?;
    let [ancestry] = matched.ancestries() else {
        return Err("only one selected nonlexical match".into());
    };
    assert_eq!(
        ancestry
            .tags()
            .map(|tag| tag.record_index())
            .collect::<Vec<_>>(),
        [Some(4), Some(3), Some(2)],
        "the matching physical duplicate reaches the required original node"
    );
    let foreign = TagTree::build(forge);
    assert!(
        matches!(
            tags.paint_ancestry_origin(matching_ancestry(&foreign)?.ancestries()),
            Err(CatalogError::SourceEvidence(
                SourceEvidenceError::ForeignEvidence
            ))
        ),
        "identical positions and GUIDs from a different tree carry no authority"
    );
    let inventory = input
        .origins()
        .uses
        .finish_with(|| Ok::<_, CatalogError>(()))?;
    let selected = tags.paint_ancestry_origin(matched.ancestries())?;
    assert_eq!(
        selected,
        tags.paint_ancestry_origin(&[*ancestry, *ancestry])?,
        "equal physical ancestry is materialized once from the already sealed registry"
    );
    assert!(
        selected.source_set_complete(),
        "the exact positive ancestry is complete"
    );
    assert_eq!(
        selected.contains_encrypted_source(),
        Some(true),
        "both modes propagate encryption from the actual original tag DataForge"
    );
    check_lexical_origin(&tags.paint_ancestry_origin(&[])?);
    if mode == ProvenanceMode::Full {
        check_scope(&selected, &inventory);
    } else {
        assert!(
            selected.source_uses_refs().is_empty(),
            "marker mode keeps no reference rows"
        );
    }
    Ok(())
}

fn check_lexical_origin(origin: &FieldOrigin) {
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(false),
        "no tag lookup is used for lexical matches"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "lexical matches have no Tag receipt"
    );
}

fn check_scope(origin: &FieldOrigin, inventory: &SourceInventory) {
    let linked = inventory
        .iter_uses()
        .filter(|used| origin.source_uses_refs().contains(used.id()));
    let mut body = Vec::new();
    let mut headers = Vec::new();
    for used in linked {
        match used.location() {
            SourceLocation::DataForge {
                record_index,
                field,
            } => {
                body.push((*record_index, field.as_str()));
            }
            SourceLocation::Subresource {
                namespace, indices, ..
            } if namespace == RecordHeaderField::NAMESPACE => {
                let [index] = indices.as_slice() else {
                    panic!("expected one physical header index, got {indices:?}");
                };
                headers.push(*index);
            }
            location => panic!("unexpected ancestry input {location:?}"),
        }
    }
    body.sort_unstable();
    headers.sort_unstable();
    assert_eq!(
        body,
        [
            (2, "children[1]"),
            (2, "tagName"),
            (3, "children[2]"),
            (4, "tagName")
        ],
        "only selected endpoints and exact child slots are used, including null-slot offsets"
    );
    assert_eq!(
        headers,
        [2, 2, 2, 3, 3, 3, 4, 4, 4],
        "unselected roots, aliases and duplicate-name records contribute no header inputs"
    );
}

fn matching_ancestry(tree: &TagTree) -> TestResult<PaintPortMatch<'_>> {
    let index = PaintTagIndex::new(tree);
    PaintPort::new(None, Some(REQUIRED))
        .match_with_ancestry(&[OFFERED.to_ascii_lowercase()], &[], &[], &index)
        .ok_or_else(|| "the original Tag tree admits the exact ancestry".into())
}

fn database() -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("Tag")
                .field("tagName", TestType::String)
                .array("children", TestType::ReferenceTo("Tag".to_owned())),
        )
        .structure(
            TestStruct::new("TagDatabase").array("tags", TestType::ReferenceTo("Tag".to_owned())),
        )
        .record(tag(1, "above", &[0, 3]))
        .record(tag(2, "unrelated", &[6]))
        .record(tag(3, REQUIRED, &[0, 4]))
        .record(tag(4, "intermediate", &[0, 0, 5]))
        .record(tag(5, OFFERED, &[]))
        .record(tag(6, OFFERED, &[]))
        .record(tag(5, "duplicate GUID", &[]))
        .record(
            TestRecord::new(7, "TagDatabase", "TagDatabase.Roots", "synthetic/tags.xml").value(
                "tags",
                TestValue::Array(vec![TestValue::Reference(2), TestValue::Reference(1)]),
            ),
        )
        .build()
}

fn tag(guid: u128, name: &str, children: &[u128]) -> TestRecord {
    TestRecord::new(guid, "Tag", format!("Tag.{name}"), "synthetic/tags.xml")
        .value("tagName", TestValue::text(name))
        .value(
            "children",
            TestValue::Array(children.iter().copied().map(TestValue::Reference).collect()),
        )
}
