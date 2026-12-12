// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    MissionLocationTag, MissionLocationTagTerm, MissionLocationTemplate,
};
use p4kx_extraction::{
    DataForgeEntry, RecordTree, SourceEncryption, SourceValueState, SourcedValue, StructValue,
    TagTree, Value as Original, ValueError,
};
use serde::Serialize;
use serde_json::Value;

use super::{Counts, TestResult};
use crate::authored_definition_witness::field;
use crate::real_archive_auto_spawns::original::Locations;
use crate::real_archive_auto_spawns::provenance::Origins;
use crate::real_archive_catalog_table_parity::{first_difference, project_full_value};
use crate::real_archive_location_configuration::selected_catalog_row;

pub(super) fn compare(
    tree: &RecordTree<'_>,
    row: &MissionLocationTemplate<'_>,
    tags: &TagTree,
    evidence: &Evidence<'_, '_>,
    counts: &mut Counts,
) -> TestResult {
    let Some(Original::Struct(data)) = tree.field("locationData") else {
        return Err("original location data is not a Struct".into());
    };
    let disabled = match data.field("disabled") {
        Some(Original::Bool(value)) => Some(*value),
        _ => None,
    };
    if row.disabled().value().copied() != disabled {
        return Err("SDK disabled value differs from source".into());
    }
    evidence.field("disabled", row.disabled())?;
    for (raw_name, field_name, cell) in [
        ("generalTags", "tags", row.tags()),
        ("aiSpawnTags", "aiSpawnTags", row.ai_spawn_tags()),
    ] {
        list(
            nested(data.field(raw_name), "tags"),
            cell,
            &evidence.field(field_name, cell)?,
            tags,
            evidence,
            counts,
        )?;
    }
    for (name, cell) in [
        ("producesTags", row.produces_tags()),
        ("consumesTags", row.consumes_tags()),
    ] {
        term(
            data.field(name),
            cell,
            &evidence.field(name, cell)?,
            tags,
            evidence,
            counts,
        )?;
    }
    Ok(())
}

fn term<'source>(
    raw: Option<&Original<'source>>,
    cell: &SourcedValue<MissionLocationTagTerm>,
    full: &Value,
    tags: &TagTree,
    evidence: &Evidence<'_, 'source>,
    counts: &mut Counts,
) -> TestResult {
    contributors(full)?;
    if let Some(value) = cell.value() {
        let full = field(full, "value")?;
        list(
            nested(raw, "positiveTags"),
            &value.positive_tags,
            field(full, "positiveTags")?,
            tags,
            evidence,
            counts,
        )?;
        list(
            nested(raw, "negativeTags"),
            &value.negative_tags,
            field(full, "negativeTags")?,
            tags,
            evidence,
            counts,
        )?;
    } else if raw.is_some_and(|raw| structure(Some(raw)).is_some())
        || cell.state() != absent_state(raw)
    {
        return Err("SDK tag term state differs from its original shape".into());
    }
    Ok(())
}

const fn absent_state(original: Option<&Original<'_>>) -> SourceValueState {
    match original {
        None => SourceValueState::Absent,
        Some(Original::Null) => SourceValueState::Null,
        Some(Original::Error(_)) => SourceValueState::Unreadable,
        _ => SourceValueState::Unsupported,
    }
}

fn structure<'tree, 'source>(
    value: Option<&'tree Original<'source>>,
) -> Option<&'tree StructValue<'source>> {
    match value? {
        Original::Struct(data) => Some(data),
        Original::Array(values) => values.iter().find_map(|value| structure(Some(value))),
        _ => None,
    }
}

fn nested<'tree, 'source>(
    value: Option<&'tree Original<'source>>,
    name: &str,
) -> Option<&'tree Original<'source>> {
    structure(value).and_then(|data| data.field(name))
}

pub(super) struct Evidence<'read, 'source> {
    row: &'read Value,
    origins: Origins<'read>,
    owner: String,
    locations: Locations<'source>,
    encrypted: Value,
}

impl<'read, 'source> Evidence<'read, 'source> {
    pub(super) fn read(
        catalog: &'read Value,
        entry: &DataForgeEntry,
        tree: &RecordTree<'source>,
    ) -> TestResult<Self> {
        Ok(Self {
            row: selected_catalog_row(catalog, tree)?,
            origins: Origins::read(catalog, entry.origin())?,
            encrypted: match entry.origin().encryption() {
                SourceEncryption::Encrypted => Value::Bool(true),
                SourceEncryption::Unencrypted => Value::Bool(false),
                _ => Value::Null,
            },
            owner: tree.record_index().to_string(),
            locations: Locations::read(tree.root()),
        })
    }

    fn field(&self, name: &str, sdk: &impl Serialize) -> TestResult<Value> {
        let full = field(self.row, name)?;
        let mut marker = full.clone();
        project_full_value(&mut marker)?;
        if let Some(path) = first_difference(&marker, &serde_json::to_value(sdk)?) {
            return Err(format!("SDK and Full catalog differ at {name}{path}").into());
        }
        self.origins.with_resolved_contributors(full)
    }

    fn operand(
        &self,
        original: &Original<'source>,
        full: &Value,
        expected_field: &str,
    ) -> TestResult {
        if full.get("containsEncryptedSource") != Some(&self.encrypted) {
            return Err("tag encryption marker differs from original DataForge".into());
        }
        let ordinal = self.locations.ordinal(original)?.to_string();
        let mut exact_slot = false;
        for used in contributors(full)? {
            let location = field(used, "location")?;
            if location.get("type").and_then(Value::as_str) != Some("subresource")
                || location.get("namespace").and_then(Value::as_str) != Some("dataforgeValue")
            {
                continue;
            }
            let indices = array_field(location, "indices")?;
            if indices.first().and_then(Value::as_str) != Some(self.owner.as_str()) {
                continue;
            }
            if !matches!(indices, [_, coordinate] if coordinate.as_str() == Some(ordinal.as_str()))
            {
                return Err("tag path carries evidence of a different original operand".into());
            }
            exact_slot |= location.get("field").and_then(Value::as_str) == Some(expected_field);
        }
        if exact_slot {
            Ok(())
        } else {
            Err("Full tag operand lost its exact authored slot".into())
        }
    }
}

fn array_field<'row>(row: &'row Value, name: &str) -> TestResult<&'row [Value]> {
    Ok(field(row, name)?.as_array().ok_or("expected an array")?)
}

fn contributors(full: &Value) -> TestResult<&[Value]> {
    let rows = array_field(full, "sourceUsesRefs")?;
    if rows.is_empty() {
        return Err("selected Full field has no source evidence".into());
    }
    Ok(rows)
}

fn list<'source>(
    original: Option<&Original<'source>>,
    projected: &SourcedValue<Vec<MissionLocationTag>>,
    full: &Value,
    tags: &TagTree,
    evidence: &Evidence<'_, 'source>,
    counts: &mut Counts,
) -> TestResult {
    contributors(full)?;
    let Some(Original::Array(raw)) = original else {
        if projected.value().is_some() || projected.state() != absent_state(original) {
            return Err("SDK tag list is present without an original Array".into());
        }
        return Ok(());
    };
    let values = projected
        .value()
        .ok_or("authored tag array absent from SDK")?;
    let full_values = array_field(full, "value")?;
    if raw.len() != values.len() || raw.len() != full_values.len() {
        return Err("SDK tag array lost an authored operand slot".into());
    }
    counts.lists += 1;
    for ((original, value), full) in raw.iter().zip(values).zip(full_values) {
        operand(
            original,
            value,
            field(full, "path")?,
            tags,
            evidence,
            counts,
        )?;
        counts.operands += 1;
    }
    Ok(())
}

fn operand<'source>(
    original: &Original<'source>,
    value: &MissionLocationTag,
    full: &Value,
    tags: &TagTree,
    evidence: &Evidence<'_, 'source>,
    counts: &mut Counts,
) -> TestResult {
    let path = value.path().map_err(|_| "SDK tag path evidence")?;
    let field = match original {
        Original::Reference(link) => {
            let expected = tags.get(link.guid()).map_or_else(
                || link.guid().to_string(),
                |tag| tag.path_view().to_string(),
            );
            if path.value().map(ToString::to_string).as_deref() != Some(expected.as_str()) {
                return Err("SDK path differs from original Tag selection".into());
            }
            counts.resolved += 1;
            "$value"
        }
        Original::Null => {
            state(path.state(), SourceValueState::Null)?;
            counts.null += 1;
            "$value"
        }
        Original::Error(ValueError::DanglingReference { guid }) => {
            state(path.state(), SourceValueState::Absent)?;
            if value.dangling_guid().map(|(actual, _)| actual) != Some(*guid) {
                return Err("SDK dangling Tag differs from original target".into());
            }
            counts.dangling += 1;
            "$error.guid"
        }
        Original::Error(_) => {
            state(path.state(), SourceValueState::Unreadable)?;
            "$value"
        }
        _ => {
            state(path.state(), SourceValueState::Unsupported)?;
            "$value"
        }
    };
    evidence.operand(original, full, field)
}

fn state(actual: SourceValueState, expected: SourceValueState) -> TestResult {
    if actual != expected {
        return Err("SDK tag operand state differs from its original source".into());
    }
    Ok(())
}
