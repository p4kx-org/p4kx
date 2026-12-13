// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::SourceUseRole;
use p4kx_media::{ContainerIdentity, Identity, Index, MediaKind, OriginProfile};
use serde::Deserialize;
use serde_json::Value;

use crate::material_origin_support as origin_rows;

use super::TestResult;

struct ExpectedField {
    kind: MediaKind,
    namespace: &'static str,
    profile: OriginProfile,
    input: &'static str,
    container: Option<&'static str>,
    pointer: &'static str,
    value: Value,
    role: SourceUseRole,
    location_namespace: &'static str,
    location_field: &'static str,
}

pub(super) fn check(base: &Path, index: &Index) -> TestResult {
    let receipts = index
        .field_origins
        .as_ref()
        .ok_or("current field origins")?;
    let streams = OriginStreams {
        fields: origin_rows::rows(base.join(&receipts.fields.path))?,
        sources: origin_rows::rows(base.join(&receipts.sources.path))?,
        uses: origin_rows::rows(base.join(&receipts.uses.path))?,
        sets: origin_rows::rows(base.join(&receipts.sets.path))?,
    };

    for expected in [
        ExpectedField {
            kind: MediaKind::Shader,
            namespace: "shader-property",
            profile: OriginProfile::ShaderProperty,
            input: "Shaders/Illum.ext",
            container: Some("mixed.pak"),
            pointer: "/data/payload/declaration/child_count",
            value: Value::from(2),
            role: SourceUseRole::Payload,
            location_namespace: "shader-property",
            location_field: "/declaration/child_count",
        },
        ExpectedField {
            kind: MediaKind::Material,
            namespace: "material-library-header",
            profile: OriginProfile::MaterialPart,
            input: "Data/mixed/shape.mtl",
            container: None,
            pointer: "/data/payload/encoding",
            value: Value::from("text"),
            role: SourceUseRole::Conversion,
            location_namespace: "materialXmlDocument",
            location_field: "encoding",
        },
    ] {
        check_field(base, index, &streams, &expected)?;
    }
    Ok(())
}

struct OriginStreams {
    fields: Vec<Value>,
    sources: Vec<Value>,
    uses: Vec<Value>,
    sets: Vec<Value>,
}

fn check_field(
    base: &Path,
    index: &Index,
    streams: &OriginStreams,
    expected: &ExpectedField,
) -> TestResult {
    let (position, identity) = check_record(base, index, expected)?;
    let Identity::Entry { containers, entry } = identity else {
        return Err("oracle record must identify a physical Entry".into());
    };
    assert_eq!(
        entry.path.replace('\\', "/"),
        expected.input,
        "record selects the original input"
    );
    let field = field_origin(&streams.fields, expected, position)?;
    let encrypted = expected.container.is_some();
    let encryption = if encrypted {
        "encrypted"
    } else {
        "unencrypted"
    };
    assert_eq!(
        field["containsEncryptedSource"], encrypted,
        "{}",
        expected.pointer
    );
    assert_eq!(field["sourceSetComplete"], true, "{}", expected.pointer);
    let contributions = origin_rows::contribution_refs(field, &streams.sets)?;
    assert!(
        !contributions.is_empty(),
        "{} has actual source uses",
        expected.pointer
    );
    let role = serde_json::to_value(expected.role)?;
    for reference in contributions {
        let used = inventory_row(&streams.uses, reference)?;
        assert_eq!(
            used["role"], role,
            "actual field contributor at {}",
            expected.pointer
        );
        assert_eq!(used["scope"], "payload", "{used}");
        assert_eq!(used["effectiveEncryption"], encryption, "{used}");
        assert_eq!(
            used.pointer("/location/namespace").and_then(Value::as_str),
            Some(expected.location_namespace),
            "{used}"
        );
        assert_eq!(
            used.pointer("/location/field").and_then(Value::as_str),
            Some(expected.location_field),
            "{used}"
        );
        let source_id = used.get("source").ok_or("source identity on contributor")?;
        let physical = inventory_row(&streams.sources, source_id)?;
        check_ancestry(physical, &streams.sources, expected, &entry, &containers)?;
    }
    Ok(())
}

fn check_record(
    base: &Path,
    index: &Index,
    expected: &ExpectedField,
) -> TestResult<(usize, Identity)> {
    let stream = index
        .kinds
        .iter()
        .find(|stream| stream.provider.kind == expected.kind)
        .ok_or("origin oracle provider stream")?;
    let rows = origin_rows::rows(base.join(&stream.artifact.path))?;
    let (position, row) = unique(rows.iter().enumerate().filter(|(_, row)| {
        row.pointer("/subresource/namespace")
            .and_then(Value::as_str)
            == Some(expected.namespace)
    }))?;
    assert_eq!(
        row.pointer(expected.pointer),
        Some(&expected.value),
        "{}",
        expected.pointer
    );
    let identity = row
        .pointer("/source/identity")
        .ok_or("record source identity")?;
    Ok((position, Identity::deserialize(identity)?))
}

fn field_origin<'a>(
    rows: &'a [Value],
    expected: &ExpectedField,
    position: usize,
) -> TestResult<&'a Value> {
    let kind = serde_json::to_value(expected.kind)?;
    let ordinal = position.to_string();
    let scoped = |row: &&Value| {
        row.pointer("/scope/stream/type").and_then(Value::as_str) == Some("records")
            && row.pointer("/scope/stream/kind") == Some(&kind)
            && row.pointer("/scope/ordinal").and_then(Value::as_str) == Some(ordinal.as_str())
    };
    let occurrence = unique(
        rows.iter()
            .filter(scoped)
            .filter(|row| row["type"] == "occurrence"),
    )?;
    assert_eq!(
        occurrence["profile"],
        serde_json::to_value(expected.profile)?,
        "record has the expected origin profile"
    );
    unique(
        rows.iter()
            .filter(scoped)
            .filter(|row| row["type"] == "field" && row["field"] == expected.pointer),
    )
}

fn check_ancestry(
    physical: &Value,
    sources: &[Value],
    expected: &ExpectedField,
    entry: &ContainerIdentity,
    containers: &[ContainerIdentity],
) -> TestResult {
    check_entry(physical, entry, expected.input)?;
    let ancestors = physical["ancestors"]
        .as_array()
        .ok_or("physical ancestry")?;
    match (expected.container, containers, ancestors.as_slice()) {
        (Some(path), [container], [ancestor]) => {
            assert_eq!(
                physical["recordFormat"], "zipCentralDirectory",
                "{physical}"
            );
            assert!(
                physical
                    .pointer("/declarations/value")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty),
                "the inner ZIP declares no encryption state"
            );
            assert_eq!(physical["storedEncryption"], "unencrypted", "{physical}");
            assert!(
                physical
                    .pointer("/zipLocalFlagsOffset/value")
                    .is_some_and(Value::is_string),
                "{physical}"
            );
            let enclosing = inventory_row(sources, ancestor)?;
            check_entry(enclosing, container, path)?;
            assert_eq!(enclosing["storedEncryption"], "encrypted", "{enclosing}");
            assert!(
                enclosing["ancestors"].as_array().is_some_and(Vec::is_empty),
                "the encrypted container is an outer Archive entry"
            );
        }
        (None, [], []) => {
            assert_eq!(physical["storedEncryption"], "unencrypted", "{physical}");
        }
        _ => return Err(format!("wrong physical ancestry for {}", expected.input).into()),
    }
    Ok(())
}

fn check_entry(physical: &Value, expected: &ContainerIdentity, path: &str) -> TestResult {
    assert_eq!(physical["kind"], "archiveEntry", "{physical}");
    assert_eq!(physical["entryIndex"], expected.entry_index, "{physical}");
    assert_eq!(
        expected.path.replace('\\', "/"),
        path,
        "serialized entry identity"
    );
    let name = physical
        .pointer("/path/value")
        .and_then(Value::as_str)
        .ok_or("physical path")?;
    assert_eq!(name.replace('\\', "/"), path, "inventory entry identity");
    Ok(())
}

fn inventory_row<'a>(rows: &'a [Value], id: &Value) -> TestResult<&'a Value> {
    unique(rows.iter().filter(|row| row.get("id") == Some(id)))
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> TestResult<T> {
    let value = matches.next().ok_or("missing selected origin oracle row")?;
    assert!(
        matches.next().is_none(),
        "selected origin oracle row must be unique"
    );
    Ok(value)
}
