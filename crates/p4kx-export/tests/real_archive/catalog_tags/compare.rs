// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use p4kx_export::catalog_queries::CatalogRecordCoverage;
use p4kx_export::catalog_queries::tags::{EntityTags, TagDefinition, TagPath, TagRoots};
use p4kx_extraction::{
    ArchiveWatch, DataForge, RecordTree, TagTree, Value as SourceValue, ValueError,
};
use serde_json::Value;

use super::{Failure, Result, ensure};

const WATCH_EVERY_RECORDS: u32 = 512;
const ENTITY_SAMPLE_LIMIT: usize = 32;
const MAX_ENTITY_SAMPLE_LIMIT: usize = 2 * ENTITY_SAMPLE_LIMIT;

#[derive(Debug, Default)]
pub(super) struct DefinitionCounts {
    pub(super) definitions: usize,
    pub(super) databases: usize,
    pub(super) unresolved: usize,
}

#[derive(Debug, Default)]
pub(super) struct EntityCounts {
    pub(super) sampled: usize,
    pub(super) nonempty: usize,
    pub(super) unresolved: usize,
}

fn payload<'a>(row: &'a Value, field: &str) -> Result<&'a Value> {
    let carrier = row
        .get(field)
        .ok_or_else(|| Failure::check("required-carrier"))?;
    ensure(carrier["state"] == "present", "present-carrier")?;
    carrier
        .get("value")
        .ok_or_else(|| Failure::check("required-value"))
}

fn indexed<Row>(rows: &[Row], index: impl Fn(&Row) -> Option<u32>) -> Result<BTreeMap<u32, &Row>> {
    let mut indexed = BTreeMap::new();
    for row in rows {
        let index = index(row).ok_or_else(|| Failure::check("physical-index"))?;
        ensure(
            indexed.insert(index, row).is_none(),
            "unique-physical-index",
        )?;
    }
    Ok(indexed)
}

pub(super) fn definitions(
    forge: &DataForge<'_>,
    definitions: &[TagDefinition<'_>],
    roots: &[TagRoots<'_>],
    coverage: &CatalogRecordCoverage,
    watch: &ArchiveWatch,
) -> Result<DefinitionCounts> {
    ensure(
        coverage.unreadable_headers.is_empty(),
        "unclassified-tag-source",
    )?;
    let definitions = indexed(definitions, |row| {
        row.source().record_index().value().copied()
    })?;
    let databases = indexed(roots, |row| row.source().record_index().value().copied())?;
    let mut counts = DefinitionCounts::default();
    let mut failed = BTreeSet::new();
    for record in forge.records() {
        if record.index().is_multiple_of(WATCH_EVERY_RECORDS) {
            watch
                .check()
                .map_err(|error| Failure::source("archive-change", error))?;
        }
        let kind = record
            .type_name()
            .map_err(|error| Failure::source("record-type", error))?;
        let (row, count) = match kind {
            "Tag" => (
                definitions.get(&record.index()).map(serde_json::to_value),
                &mut counts.definitions,
            ),
            "TagDatabase" => (
                databases.get(&record.index()).map(serde_json::to_value),
                &mut counts.databases,
            ),
            _ => continue,
        };
        let Ok(tree) = record.tree() else {
            ensure(row.is_none(), "failed-source-has-no-row")?;
            ensure(
                coverage.unreadable_bodies.contains(&record.index()),
                "failed-source-coverage",
            )?;
            failed.insert(record.index());
            continue;
        };
        let row = row
            .ok_or_else(|| Failure::check("readable-source-row"))?
            .map_err(|error| Failure::source("row-json", error))?;
        counts.unresolved += declaration(&tree, &row, kind)?;
        *count += 1;
    }
    ensure(
        counts.definitions == definitions.len() && counts.databases == databases.len(),
        "exact-readable-cardinality",
    )?;
    ensure(
        failed.len() == coverage.unreadable_bodies.len(),
        "exact-failed-source-coverage",
    )?;
    ensure(counts.definitions > 0, "nonempty-installed-taxonomy")?;
    Ok(counts)
}

fn declaration(tree: &RecordTree<'_>, row: &Value, kind: &str) -> Result<usize> {
    ensure(
        payload(row, "guid")?.as_str() == Some(tree.guid().to_string().as_str()),
        "source-guid",
    )?;
    ensure(
        payload(row, "recordPath")?.as_str() == Some(tree.record_path()),
        "source-path",
    )?;
    if kind == "Tag" {
        scalar(tree.field("tagName"), row, "tagName")?;
        scalar(tree.field("legacyGUID"), row, "legacyGuid")?;
        array(tree.field("children"), row, "children")
    } else {
        array(tree.field("tags"), row, "tags")
    }
}

pub(super) fn entities(
    forge: &DataForge<'_>,
    declarations: &[EntityTags<'_>],
) -> Result<EntityCounts> {
    let mut counts = EntityCounts::default();
    let sampled = declarations.iter().take(MAX_ENTITY_SAMPLE_LIMIT);
    for row in sampled {
        if counts.sampled >= ENTITY_SAMPLE_LIMIT && counts.nonempty != 0 {
            break;
        }
        let row = serde_json::to_value(row).map_err(|error| Failure::source("row-json", error))?;
        let index = payload(&row, "recordIndex")?
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| Failure::check("entity-index"))?;
        let record = forge
            .record(index)
            .ok_or_else(|| Failure::check("entity-source"))?;
        let tree = record
            .tree()
            .map_err(|error| Failure::source("entity-tree", error))?;
        ensure(
            tree.type_name() == "EntityClassDefinition",
            "entity-owner-type",
        )?;
        ensure(
            payload(&row, "guid")?.as_str() == Some(tree.guid().to_string().as_str()),
            "entity-owner-guid",
        )?;
        let original = tree.field("tags");
        counts.nonempty +=
            usize::from(matches!(original, Some(SourceValue::Array(values)) if !values.is_empty()));
        counts.unresolved += array(original, &row, "tags")?;
        counts.sampled += 1;
    }
    ensure(counts.sampled > 0, "nonempty-entity-sample")?;
    ensure(counts.nonempty > 0, "nonempty-entity-tag-witness")?;
    Ok(counts)
}

fn state(row: &Value, field: &str, expected: &str) -> Result {
    let carrier = row
        .get(field)
        .ok_or_else(|| Failure::check("required-carrier"))?;
    ensure(
        carrier["state"] == expected && (expected == "present" || carrier["value"].is_null()),
        "source-state",
    )
}

fn scalar(source: Option<&SourceValue<'_>>, row: &Value, field: &str) -> Result {
    match source {
        Some(SourceValue::String(value)) => ensure(
            payload(row, field)?.as_str() == Some(*value),
            "source-string",
        ),
        Some(SourceValue::UInt32(value)) => ensure(
            payload(row, field)?.as_u64() == Some(u64::from(*value)),
            "source-uint32",
        ),
        None => state(row, field, "absent"),
        Some(SourceValue::Null) => state(row, field, "null"),
        Some(SourceValue::Error(_)) => state(row, field, "unreadable"),
        _ => state(row, field, "invalid"),
    }
}

fn array(source: Option<&SourceValue<'_>>, row: &Value, field: &str) -> Result<usize> {
    match source {
        Some(SourceValue::Array(values)) => {
            let emitted = payload(row, field)?
                .as_array()
                .ok_or_else(|| Failure::check("array-payload"))?;
            ensure(values.len() == emitted.len(), "array-cardinality")?;
            let mut unresolved = 0;
            for (source, carrier) in values.iter().zip(emitted) {
                unresolved += reference(source, carrier)?;
            }
            Ok(unresolved)
        }
        None => state(row, field, "absent").map(|()| 0),
        Some(SourceValue::Null) => state(row, field, "null").map(|()| 0),
        Some(SourceValue::Error(_)) => state(row, field, "unreadable").map(|()| 0),
        _ => state(row, field, "invalid").map(|()| 0),
    }
}

fn reference(source: &SourceValue<'_>, carrier: &Value) -> Result<usize> {
    let (guid, unresolved) = match source {
        SourceValue::Reference(reference) => (
            reference.guid(),
            usize::from(reference.type_name() != "Tag"),
        ),
        SourceValue::Error(
            ValueError::DanglingReference { guid }
            | ValueError::UnexpectedReferenceType { guid, .. },
        ) => (*guid, 1),
        SourceValue::Null => {
            return ensure(
                carrier["state"] == "null" && carrier["value"].is_null(),
                "null-slot",
            )
            .map(|()| 0);
        }
        SourceValue::Error(_) => {
            return ensure(
                carrier["state"] == "unreadable" && carrier["value"].is_null(),
                "unreadable-slot",
            )
            .map(|()| 0);
        }
        _ => {
            return ensure(
                carrier["state"] == "invalid" && carrier["value"].is_null(),
                "invalid-slot",
            )
            .map(|()| 0);
        }
    };
    ensure(carrier["state"] == "present", "retained-reference")?;
    ensure(
        carrier.pointer("/value/guid/value").and_then(Value::as_str)
            == Some(guid.to_string().as_str()),
        "reference-guid",
    )?;
    Ok(unresolved)
}

pub(super) fn paths(tree: &TagTree, emitted: &[TagPath]) -> Result {
    ensure(tree.len() == emitted.len(), "path-cardinality")?;
    for (tag, row) in tree.iter().zip(emitted) {
        let row = serde_json::to_value(row).map_err(|error| Failure::source("row-json", error))?;
        ensure(
            payload(&row, "guid")?.as_str() == Some(tag.guid().to_string().as_str()),
            "path-guid",
        )?;
        ensure(
            payload(&row, "path")?.as_str() == Some(tag.path()),
            "path-text",
        )?;
        ensure(
            payload(&row, "depth")?.as_u64() == u64::try_from(tag.depth()).ok(),
            "path-depth",
        )?;
        ensure(
            payload(&row, "listed")?.as_bool() == Some(tag.is_listed()),
            "path-listing",
        )?;
        let parent = payload(&row, "parent")?;
        match tag.parent() {
            None => ensure(parent["type"] == "root", "root-parent")?,
            Some(parent_tag) => ensure(
                parent["type"] == "tag"
                    && parent.pointer("/guid/value").and_then(Value::as_str)
                        == Some(parent_tag.guid().to_string().as_str()),
                "chosen-parent",
            )?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::Guid;
    use serde_json::{Value, json};

    use super::{Failure, Result, SourceValue, ValueError};

    #[test]
    fn original_array_slots_reject_dropped_and_reordered_occurrences() -> Result {
        let guid = "11111111-1111-1111-1111-111111111111"
            .parse::<Guid>()
            .map_err(|error| Failure::source("synthetic-guid", error))?;
        let source = SourceValue::Array(
            vec![
                SourceValue::Null,
                SourceValue::Error(ValueError::DanglingReference { guid }),
                SourceValue::Error(ValueError::DanglingReference { guid }),
            ]
            .into_boxed_slice(),
        );
        let repeated =
            || json!({"state": "present", "value": {"guid": {"value": guid.to_string()}}});
        let mut row = json!({"tags": {"state": "present", "value": [
            {"state": "null", "value": null}, repeated(), repeated()
        ]}});
        assert_eq!(
            super::array(Some(&source), &row, "tags")?,
            2,
            "unresolved physical slots are retained separately"
        );
        slots(&mut row)?.swap(0, 1);
        assert!(
            super::array(Some(&source), &row, "tags").is_err(),
            "moving a null prefix changes the authored order"
        );
        slots(&mut row)?.swap(0, 1);
        super::ensure(slots(&mut row)?.pop().is_some(), "synthetic-removed-slot")?;
        assert!(
            super::array(Some(&source), &row, "tags").is_err(),
            "removing one repeated GUID loses an original occurrence"
        );
        Ok(())
    }

    #[test]
    fn an_absent_array_cannot_be_substituted_for_a_present_empty_array() -> Result {
        let source = SourceValue::Array(Box::new([]));
        let empty = json!({"tags": {"state": "present", "value": []}});
        let absent = json!({"tags": {"state": "absent", "value": null}});
        super::array(Some(&source), &empty, "tags")?;
        super::array(None, &absent, "tags")?;
        assert!(
            super::array(None, &empty, "tags").is_err(),
            "a missing source field cannot become a present array"
        );
        assert!(
            super::array(Some(&source), &absent, "tags").is_err(),
            "an authored empty array cannot become absent"
        );
        Ok(())
    }

    fn slots(row: &mut Value) -> Result<&mut Vec<Value>> {
        row.get_mut("tags")
            .and_then(|field| field.get_mut("value"))
            .and_then(Value::as_array_mut)
            .ok_or_else(|| Failure::check("synthetic-array"))
    }
}
