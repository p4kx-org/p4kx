// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::{StructValue, Value};

/// Returns the struct a value holds, or `None` for anything else.
pub(crate) const fn as_struct<'v, 'f>(value: &'v Value<'f>) -> Option<&'v StructValue<'f>> {
    match value {
        Value::Struct(structure) => Some(structure),
        _ => None,
    }
}

/// Returns the struct in the field `name`, or `None` when it holds none.
pub(crate) fn struct_field<'v, 'f>(
    structure: &'v StructValue<'f>,
    name: &str,
) -> Option<&'v StructValue<'f>> {
    structure.field(name).and_then(as_struct)
}

/// Returns the structs in the array field `name`, skipping elements that hold none.
pub(crate) fn struct_items<'v, 'f>(
    structure: &'v StructValue<'f>,
    name: &str,
) -> impl Iterator<Item = &'v StructValue<'f>> {
    indexed_struct_items(structure, name).map(|(_, structure)| structure)
}

pub(crate) fn indexed_struct_items<'v, 'f>(
    structure: &'v StructValue<'f>,
    name: &str,
) -> impl Iterator<Item = (usize, &'v StructValue<'f>)> {
    let items = match structure.field(name) {
        Some(Value::Array(items)) => &items[..],
        _ => &[],
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| as_struct(item).map(|structure| (index, structure)))
}

/// Returns whether the array field `name` holds at least one element.
pub(crate) fn has_items(structure: &StructValue<'_>, name: &str) -> bool {
    matches!(structure.field(name), Some(Value::Array(items)) if !items.is_empty())
}

/// Returns the text of a string, localisation key or enum field, or an empty string.
pub(crate) fn text<'f>(structure: &StructValue<'f>, name: &str) -> &'f str {
    structure.field(name).map_or("", value_text)
}

/// Returns the text of a string, localisation key or enum value, or an empty string.
pub(crate) const fn value_text<'f>(value: &Value<'f>) -> &'f str {
    match optional_text(value) {
        Some(text) => text,
        None => "",
    }
}

pub(crate) const fn optional_text<'f>(value: &Value<'f>) -> Option<&'f str> {
    match value {
        Value::String(text) | Value::Locale(text) | Value::Enum(text) => Some(text),
        _ => None,
    }
}

#[test]
fn a_declared_empty_type_differs_from_an_unavailable_type() {
    assert_eq!(optional_text(&Value::Null), None);
    assert_eq!(optional_text(&Value::String("")), Some(""));
    assert_eq!(value_text(&Value::Null), value_text(&Value::String("")));
}

/// Returns the texts of an array field of strings, localisation keys or enum values.
pub(crate) fn texts(structure: &StructValue<'_>, name: &str) -> Vec<String> {
    match structure.field(name) {
        Some(Value::Array(items)) => items
            .iter()
            .map(value_text)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// Returns an integer field as `u32`, or `None` when it holds no integer in range.
pub(crate) fn unsigned(structure: &StructValue<'_>, name: &str) -> Option<u32> {
    unsigned_value(structure.field(name)?)
}

/// Returns the integers of an array field that are in range as `u32`.
pub(crate) fn unsigned_list(structure: &StructValue<'_>, name: &str) -> Vec<u32> {
    match structure.field(name) {
        Some(Value::Array(items)) => items.iter().filter_map(unsigned_value).collect(),
        _ => Vec::new(),
    }
}

fn unsigned_value(value: &Value<'_>) -> Option<u32> {
    match value {
        Value::UInt8(value) => Some(u32::from(*value)),
        Value::UInt16(value) => Some(u32::from(*value)),
        Value::UInt32(value) => Some(*value),
        Value::UInt64(value) => u32::try_from(*value).ok(),
        Value::Int8(value) => u32::try_from(*value).ok(),
        Value::Int16(value) => u32::try_from(*value).ok(),
        Value::Int32(value) => u32::try_from(*value).ok(),
        Value::Int64(value) => u32::try_from(*value).ok(),
        _ => None,
    }
}

/// Returns a numeric field as `f64`, or `None` when it holds none.
pub(crate) fn float(structure: &StructValue<'_>, name: &str) -> Option<f64> {
    value_float(structure.field(name)?)
}

pub(crate) fn value_float(value: &Value<'_>) -> Option<f64> {
    match value {
        Value::Single(value) => Some(f64::from(*value)),
        Value::Double(value) => Some(*value),
        _ => None,
    }
}

/// Returns the fields `x`, `y` and `z` of a struct as floats, zero where one is missing.
pub(crate) fn xyz(structure: Option<&StructValue<'_>>) -> [f32; 3] {
    ["x", "y", "z"].map(|name| match structure.and_then(|s| s.field(name)) {
        Some(Value::Single(value)) => *value,
        Some(Value::Double(value)) => narrow(*value),
        _ => 0.0,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a double coordinate is given at single precision"
)]
pub(crate) const fn narrow(value: f64) -> f32 {
    value as f32
}
