// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use serde_json::Value;

type Pending = Vec<(usize, String, String)>;

pub(super) fn location(arena: &Value, target: usize) -> Option<String> {
    let mut pending = Vec::new();
    fields(arena.get("roots")?.as_array()?, "", &mut pending)?;
    let values = arena.get("values")?.as_array()?;
    let mut visited = BTreeSet::new();
    while let Some((index, path, storage)) = pending.pop() {
        if !visited.insert(index) {
            return None;
        }
        if index == target {
            return Some(format!("{path} (storage={storage})"));
        }
        let body = values.get(index)?.pointer("/value/value")?;
        match body.get("type").and_then(Value::as_str) {
            Some("struct") => fields(body.get("fields")?.as_array()?, &path, &mut pending)?,
            Some("array") => {
                for (ordinal, reference) in body.get("elements")?.as_array()?.iter().enumerate() {
                    pending.push((
                        reference_index(reference)?,
                        format!("{path}[{ordinal}]"),
                        storage.clone(),
                    ));
                }
            }
            _ => {}
        }
    }
    None
}

fn fields(fields: &[Value], prefix: &str, pending: &mut Pending) -> Option<()> {
    for field in fields {
        let name = field.pointer("/name/value")?.as_str()?;
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}.{name}")
        };
        let storage = field
            .pointer("/declaration/dataType/value")?
            .as_str()?
            .to_owned();
        pending.push((reference_index(field.get("value")?)?, path, storage));
    }
    Some(())
}

fn reference_index(reference: &Value) -> Option<usize> {
    reference.get("valueIndex")?.as_str()?.parse().ok()
}

#[test]
fn error_context_resolves_original_nested_fields_and_array_positions() {
    use serde_json::json;
    let arena = json!({
        "roots":[{"name":{"value":"entries"},"declaration":{"dataType":{"value":"class"}},"value":{"valueIndex":"0"}}],
        "values":[
            {"value":{"value":{"type":"array","elements":[{"valueIndex":"1"}]}}},
            {"value":{"value":{"type":"struct","fields":[{"name":{"value":"weight"},"declaration":{"dataType":{"value":"single"}},"value":{"valueIndex":"2"}}]}}},
            {"value":{"value":{"type":"number"}}}
        ]
    });
    assert_eq!(
        location(&arena, 2).as_deref(),
        Some("entries[0].weight (storage=single)"),
        "the failing node resolves through original fields and ordered array slots"
    );
    assert_eq!(
        location(&arena, 3),
        None,
        "an unbound value has no inferred source path"
    );
}
