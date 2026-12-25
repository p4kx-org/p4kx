// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::tags::{
    TagDeclarationFamily, TagDeclarationRows, TagDeclarationSnapshot, with_tag_declarations,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogPublicationMode, build_catalog_from};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceStatus, SourceValueState};
use p4kx_testkit::DataForgeBuilder;
use serde::Serialize;
use serde_json::{Value, json};

use crate::catalog_tags_fixture as fixture;
use crate::catalog_tags_states;
use crate::commodity_v3_fixture::{self as archive_fixture, DcbOrigin, TestResult};
use crate::commodity_v3_source_inventory::{body, reference_closure, uses};
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

#[test]
fn tag_declaration_sdk_matches_the_encrypted_catalog_graph() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = archive_fixture::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog: Value = serde_json::from_slice(
        build_catalog_from(&archive, &entry, options.with_full_provenance())?.json(),
    )?;
    CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?.with_tag_declarations(
        TagDeclarationFamily::All,
        CatalogRecordSelection::All,
        None,
        |snapshot| verify_graph(&snapshot, &catalog),
    )??;
    verify_edges(&catalog)
}

fn verify_graph(snapshot: &TagDeclarationSnapshot<'_>, catalog: &Value) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let definitions = snapshot
        .definitions
        .as_ref()
        .ok_or("requested definitions")?;
    let roots = snapshot.roots.as_ref().ok_or("requested root arrays")?;
    let document = json!({
        "definitions": {"tags": {"availability": definitions.availability, "rows": definitions.rows}},
        "declarations": {"tagRoots": {"availability": roots.availability, "rows": roots.rows}},
    });
    for pointer in ["/definitions/tags", "/declarations/tagRoots"] {
        let mut expected = fixture::at(catalog, pointer)?.clone();
        project_full_value(&mut expected)?;
        assert_eq!(
            document.pointer(pointer),
            Some(&expected),
            "the SDK preserves the canonical table at {pointer}"
        );
    }
    Ok(())
}

fn verify_edges(catalog: &Value) -> TestResult {
    reference_closure(catalog)?;
    let vertex = "/definitions/tags/rows/0/children/value";
    let edge = fixture::at(catalog, &format!("{vertex}/3"))?;
    assert_eq!(
        edge.get("containsEncryptedSource"),
        Some(&json!(true)),
        "the authored child slot is encrypted"
    );
    assert!(
        uses(catalog, edge)?.contains(&(0, body("children[3]"), String::from("payload"))),
        "the authored edge keeps its physical array coordinate"
    );
    assert_ne!(
        edge.get("sourceUsesRefs"),
        fixture::at(catalog, &format!("{vertex}/4"))?.get("sourceUsesRefs"),
        "two repeated edges preserve their separate source positions"
    );
    Ok(())
}

#[test]
fn tag_declaration_sdk_scopes_aliases_and_root_targets() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let leaf = forge.record(1).ok_or("original leaf Record")?.guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_tag_declarations(
        TagDeclarationFamily::Definitions,
        CatalogRecordSelection::Guid(leaf),
        None,
        verify_aliases,
    )??;
    parsed.with_tag_declarations(
        TagDeclarationFamily::Roots,
        CatalogRecordSelection::RecordIndex(4),
        None,
        verify_root,
    )?
}

fn verify_aliases(snapshot: TagDeclarationSnapshot<'_>) -> TestResult {
    assert!(
        snapshot.roots.is_none(),
        "only the selected family is projected"
    );
    let tags = snapshot.definitions.ok_or("declared Tag definitions")?;
    let [leaf, alias] = tags.rows.as_slice() else {
        return Err("both physical GUID occurrences must be present".into());
    };
    for (row, index, name) in [(leaf, 1, "Same"), (alias, 5, "Shadow")] {
        assert_eq!(
            row.source().record_index().value(),
            Some(&index),
            "GUID occurrences are ordered by physical index"
        );
        assert_eq!(row.tag_name().value(), Some(&name), "authored alias name");
        assert_eq!(
            row.tag_name().origin().contains_encrypted_source(),
            Some(false),
            "plaintext is proven for a complete original name"
        );
    }
    Ok(())
}

fn verify_root(snapshot: TagDeclarationSnapshot<'_>) -> TestResult {
    assert!(
        snapshot.definitions.is_none(),
        "root lookups return only declarations"
    );
    let roots = snapshot.roots.ok_or("original TagDatabase array")?;
    let [row] = roots.rows.as_slice() else {
        return Err("one exact physical TagDatabase declaration".into());
    };
    assert_eq!(row.source().record_index().value(), Some(&4), "exact owner");
    let [null, _, root, _, duplicate] = row.tags().value().ok_or("authored root array")?.as_slice()
    else {
        return Err("five original root occurrences".into());
    };
    assert_eq!(null.state(), SourceValueState::Null, "explicit null slot");
    for cell in [root, duplicate] {
        let target = cell.value().ok_or("original Tag reference")?;
        assert_eq!(
            target.target_record_index().value(),
            Some(&0),
            "reference carries the external physical Tag header"
        );
        assert_eq!(
            cell.origin().contains_encrypted_source(),
            Some(false),
            "the original slot is plaintext"
        );
    }
    assert_marker_inventory(&snapshot.source_inventory);
    Ok(())
}

#[test]
fn tag_declaration_sdk_distinguishes_absent_families_from_empty_selection() -> TestResult {
    for (database, expected) in [
        (DataForgeBuilder::new().version(8), "absent"),
        (fixture::schema(), "available"),
    ] {
        let (_directory, archive) = archive_fixture::open(&database, DcbOrigin::Plain)?;
        CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?.with_tag_declarations(
            TagDeclarationFamily::All,
            CatalogRecordSelection::RecordIndex(u32::MAX),
            None,
            |snapshot| check_empty(snapshot, expected),
        )??;
    }
    Ok(())
}

fn check_empty(snapshot: TagDeclarationSnapshot<'_>, expected: &str) -> TestResult {
    let tags = snapshot.definitions.ok_or("requested tag definitions")?;
    let roots = snapshot.roots.ok_or("requested root arrays")?;
    for (empty, availability) in [
        (tags.rows.is_empty(), tags.availability),
        (roots.rows.is_empty(), roots.availability),
    ] {
        assert!(empty, "the missing physical index cannot yield rows");
        assert!(
            !matches!(availability, DatasetAvailability::Unavailable),
            "family declarations were readable"
        );
        assert_eq!(
            serde_json::to_value(availability)?,
            json!(expected),
            "selection is independent of the declared source family"
        );
    }
    assert_marker_inventory(&snapshot.source_inventory);
    Ok(())
}

#[test]
fn tag_declaration_sdk_honors_cancellation() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Plain)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let result: Result<(), _> = with_tag_declarations(
        &archive,
        TagDeclarationFamily::Definitions,
        CatalogRecordSelection::All,
        Some(&cancel),
        |_| panic!("a cancelled query must not publish a snapshot"),
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "explicit cancellation"
    );
    Ok(())
}

#[test]
fn tag_declaration_values_keep_aliases_root_slots_and_family_selection() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::graph(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let leaf = entry.open()?.record(1).ok_or("Tag leaf")?.guid();
    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    for (family, selection) in [
        (TagDeclarationFamily::All, CatalogRecordSelection::All),
        (
            TagDeclarationFamily::Definitions,
            CatalogRecordSelection::Guid(leaf),
        ),
        (
            TagDeclarationFamily::Roots,
            CatalogRecordSelection::RecordIndex(4),
        ),
        (
            TagDeclarationFamily::All,
            CatalogRecordSelection::RecordIndex(u32::MAX),
        ),
    ] {
        parsed.values_only().with_tag_declarations(
            family,
            selection,
            None,
            |values| -> TestResult {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "explicit opt-in"
                );
                parsed.with_tag_declarations(family, selection, None, |checked| {
                    assert_eq!(values.build, checked.build, "Archive build");
                    compare_family(checked.definitions.as_ref(), values.definitions.as_ref())?;
                    compare_family(checked.roots.as_ref(), values.roots.as_ref())
                })?
            },
        )??;
    }
    Ok(())
}

fn compare_family(
    checked: Option<&TagDeclarationRows<impl Serialize>>,
    values: Option<&TagDeclarationRows<impl Serialize>>,
) -> TestResult {
    match (checked, values) {
        (None, None) => Ok(()),
        (Some(checked), Some(values)) => {
            assert_eq!(
                json!(checked.availability),
                json!(values.availability),
                "family"
            );
            sdk_marker_values::check(&checked.rows, &values.rows)
        }
        _ => Err("unexpected declaration family".into()),
    }
}

#[test]
fn tag_declaration_values_retain_the_original_unreadable_body() -> TestResult {
    let (_directory, archive) = archive_fixture::open(
        &catalog_tags_states::unreadable_tag_definition(),
        DcbOrigin::Plain,
    )?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    session.parsed(None)?.values_only().with_tag_declarations(
        TagDeclarationFamily::Definitions,
        CatalogRecordSelection::All,
        None,
        |values| -> TestResult {
            assert_eq!(values.selection.unreadable_bodies, [0], "physical index");
            assert!(
                values.definitions.ok_or("Tag family")?.rows.is_empty(),
                "failed body"
            );
            Ok(())
        },
    )?
}

#[test]
fn tag_values_cancellation_prevents_every_callback() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::entities(), DcbOrigin::Plain)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let token = CancelToken::new();
    token.cancel();
    let selection = CatalogRecordSelection::All;
    let stop = Some(&token);
    let results: [Result<(), CatalogError>; 3] = [
        values.with_entity_tags(selection, stop, |_| panic!("cancelled Entity tags")),
        values.with_tag_declarations(TagDeclarationFamily::All, selection, stop, |_| {
            panic!("cancelled tag declarations")
        }),
        values.with_tag_paths(selection, stop, |_| panic!("cancelled tag graph")),
    ];
    for result in results {
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "typed cancellation"
        );
    }
    Ok(())
}
