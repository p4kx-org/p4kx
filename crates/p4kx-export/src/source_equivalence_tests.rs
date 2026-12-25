// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DecimalU64, EvidenceMode, ProvenanceMode, SourceUses, SourceValue};

use crate::resource_float::{ResourceFloat32, ResourceFloat64};
use crate::resource_number::ResourceNumber;

use super::super::{
    OriginalValueErrorFacts, SourceDataType, SourceDeclaration, SourceField, SourceNode,
    SourcePayload, SourceText, SourceValueRef,
};

fn markers() -> SourceUses {
    SourceUses::for_field_projection(EvidenceMode::Checked)
}

const fn link(index: u64) -> SourceValueRef {
    SourceValueRef {
        value_index: DecimalU64::new(index),
    }
}

fn field(sources: &SourceUses, index: u64) -> SourceField<'static> {
    SourceField {
        name: sources.value(SourceValue::Present("x"), &[], true),
        declaration: SourceDeclaration {
            data_type: sources.value(SourceValue::Present(SourceDataType::Single), &[], true),
            is_array: sources.value(SourceValue::Present(false), &[], true),
            target: sources.value(SourceValue::Present(0), &[], true),
        },
        value: link(index),
    }
}

fn node<'source>(sources: &SourceUses, payload: SourcePayload<'source>) -> SourceNode<'source> {
    SourceNode {
        value: sources.value(SourceValue::Present(payload), &[], true),
        original_error: None,
    }
}

#[test]
fn candidate_fields_require_exact_declarations_and_links() {
    let sources = markers();
    let left = [field(&sources, 0)];
    let right = [field(&sources, 0)];
    assert!(
        super::same_fields(&left, &right),
        "matching fields must share"
    );
    assert_eq!(
        super::fields_key(&left),
        super::fields_key(&right),
        "equal keys"
    );
    let mut renamed = field(&sources, 0);
    renamed.name = sources.value(SourceValue::Present("X"), &[], true);
    let mut typed = field(&sources, 0);
    typed.declaration.data_type =
        sources.value(SourceValue::Present(SourceDataType::Double), &[], true);
    let mut array = field(&sources, 0);
    array.declaration.is_array = sources.value(SourceValue::Present(true), &[], true);
    let mut target = field(&sources, 0);
    target.declaration.target = sources.value(SourceValue::Present(1), &[], true);
    let mut incomplete = field(&sources, 0);
    incomplete.declaration.target = sources.value(SourceValue::Present(0), &[], false);
    for other in [
        renamed,
        typed,
        array,
        target,
        incomplete,
        field(&sources, 1),
    ] {
        assert!(
            !super::same_fields(&left, &[other]),
            "a candidate must match every field part"
        );
    }
    assert!(!super::same_fields(&left, &[]), "different field counts");
}

#[test]
fn full_evidence_cannot_share_even_with_itself() {
    let full = SourceUses::with_provenance_mode(ProvenanceMode::Full);
    let left = [field(&full, 0)];
    assert_eq!(
        super::fields_key(&left),
        None,
        "full fields must bypass the pool"
    );
    assert!(
        !super::same_fields(&left, &left),
        "full root evidence must stay local"
    );
    let nodes = [node(&full, SourcePayload::Boolean { value: true })];
    assert_eq!(
        super::nodes_key(&nodes),
        None,
        "full values must bypass the pool"
    );
    assert!(
        !super::same_nodes(&nodes, &nodes),
        "full values must stay local"
    );
}

#[test]
fn field_keys_limit_both_entry_count_and_name_bytes() {
    let sources = markers();
    let mut fields: Vec<_> = (0..super::MAX_ENTRIES)
        .map(|_| field(&sources, 0))
        .collect();
    assert!(super::fields_key(&fields).is_some(), "exact field limit");
    fields.push(field(&sources, 0));
    assert_eq!(super::fields_key(&fields), None, "one excess field");

    let long_name = "x".repeat(super::MAX_TEXT_BYTES);
    let named = SourceField {
        name: sources.value(SourceValue::Present(long_name.as_str()), &[], true),
        ..field(&sources, 0)
    };
    assert!(
        super::fields_key(std::slice::from_ref(&named)).is_some(),
        "exact name limit"
    );
    assert_eq!(
        super::fields_key(&[named, field(&sources, 1)]),
        None,
        "field names share a byte limit"
    );
}

#[test]
fn node_keys_count_nested_fields_and_links_together() {
    let sources = markers();
    let structure = || {
        node(
            &sources,
            SourcePayload::Struct {
                source_type: sources.value(SourceValue::Present("Vec3"), &[], true),
                fields: vec![field(&sources, 0)],
            },
        )
    };
    let array = |count| {
        node(
            &sources,
            SourcePayload::Array {
                elements: vec![link(0); count],
            },
        )
    };
    let links = super::MAX_ENTRIES - 3;
    assert!(
        super::nodes_key(&[structure(), array(links)]).is_some(),
        "two nodes, one field and links up to the exact limit"
    );
    assert_eq!(
        super::nodes_key(&[structure(), array(links + 1)]),
        None,
        "one excess link in the second node"
    );
}

#[test]
fn node_keys_count_reused_text_and_nested_names_in_bytes() {
    let sources = markers();
    let text = "é".repeat(super::MAX_TEXT_BYTES / 4);
    let string = || {
        node(
            &sources,
            SourcePayload::String {
                value: SourceText::Public { source_text: &text },
            },
        )
    };
    let locale = || {
        node(
            &sources,
            SourcePayload::Locale {
                value: SourceText::GameText { source_text: &text },
            },
        )
    };
    assert!(
        super::nodes_key(&[string(), locale()]).is_some(),
        "exact byte limit"
    );
    let extra = node(&sources, SourcePayload::Enum { value: "x" });
    assert_eq!(
        super::nodes_key(&[string(), locale(), extra]),
        None,
        "one excess enum byte"
    );
    let type_name = "v".repeat(super::MAX_TEXT_BYTES / 2);
    let structure = node(
        &sources,
        SourcePayload::Struct {
            source_type: sources.value(SourceValue::Present(type_name.as_str()), &[], true),
            fields: vec![field(&sources, 0)],
        },
    );
    assert_eq!(
        super::nodes_key(&[string(), structure]),
        None,
        "type and nested field names must count alongside the string"
    );
}

#[test]
fn nested_fields_and_structure_types_are_checked() {
    let sources = markers();
    let full = SourceUses::with_provenance_mode(ProvenanceMode::Full);
    let structure = |type_sources: &SourceUses, fields: Vec<SourceField<'static>>| {
        [node(
            &sources,
            SourcePayload::Struct {
                source_type: type_sources.value(SourceValue::Present("Vec3"), &[], true),
                fields,
            },
        )]
    };
    let first = structure(&sources, vec![field(&sources, 0)]);
    let second = structure(&sources, vec![field(&sources, 0)]);
    assert!(
        super::same_nodes(&first, &second),
        "equivalent nested fields"
    );
    assert!(
        super::nodes_key(&first).is_some(),
        "nested fields can share"
    );
    assert_eq!(
        super::nodes_key(&first),
        super::nodes_key(&second),
        "equal nested keys"
    );
    let changed = structure(&sources, vec![field(&sources, 1)]);
    assert!(!super::same_nodes(&first, &changed), "nested link differs");
    let full_type = structure(&full, vec![field(&sources, 0)]);
    let full_field = structure(&sources, vec![field(&full, 0)]);
    for invalid in [full_type, full_field] {
        assert_eq!(super::nodes_key(&invalid), None, "nested full evidence");
        assert!(
            !super::same_nodes(&invalid, &invalid),
            "nested full evidence must stay local"
        );
    }
}

#[test]
fn exact_float_bits_and_integer_widths_survive_candidate_lookup() {
    let sources = markers();
    let numeric = |value| [node(&sources, SourcePayload::Number { value })];
    let single = |value| numeric(ResourceNumber::Single(ResourceFloat32::new(value)));
    let double = |value| numeric(ResourceNumber::Double(ResourceFloat64::new(value)));
    let nan = || single(f32::from_bits(0x7fc0_0001));
    assert!(super::same_nodes(&nan(), &nan()), "same NaN payload");
    assert_eq!(
        super::nodes_key(&nan()),
        super::nodes_key(&nan()),
        "NaN hash"
    );
    assert!(
        !super::same_nodes(&nan(), &single(f32::from_bits(0x7fc0_0002))),
        "distinct NaN payloads"
    );
    assert!(
        !super::same_nodes(&double(0.0), &double(-0.0)),
        "signed zero matters"
    );
    assert!(
        !super::same_nodes(&single(1.0), &double(1.0)),
        "float widths matter"
    );
    let narrow = numeric(ResourceNumber::Int8 { value: 1 });
    let wide = numeric(ResourceNumber::Int16 { value: 1 });
    assert!(!super::same_nodes(&narrow, &wide), "integer widths matter");
}

#[test]
fn text_domains_and_element_order_are_part_of_the_payload() {
    let sources = markers();
    let scalar = |payload| [node(&sources, payload)];
    let public = || SourceText::Public { source_text: "a" };
    let string = scalar(SourcePayload::String { value: public() });
    let game = scalar(SourcePayload::String {
        value: SourceText::GameText { source_text: "a" },
    });
    let locale = scalar(SourcePayload::Locale { value: public() });
    assert!(!super::same_nodes(&string, &game), "protected text domain");
    assert!(!super::same_nodes(&string, &locale), "locale and string");
    let array = |a, b| {
        scalar(SourcePayload::Array {
            elements: vec![link(a), link(b)],
        })
    };
    assert!(
        super::same_nodes(&array(1, 2), &array(1, 2)),
        "ordered array"
    );
    assert!(
        !super::same_nodes(&array(1, 2), &array(2, 1)),
        "reordered array"
    );
    assert!(!super::same_nodes(&string, &[]), "different node counts");
}

#[test]
fn markers_preserve_state_completeness_and_assessment() {
    let sources = markers();
    let unchecked = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    let empty = |inventory: &SourceUses, value, complete| {
        [SourceNode {
            value: inventory.value(value, &[], complete),
            original_error: None,
        }]
    };
    let absent = empty(&sources, SourceValue::Absent, false);
    let null = empty(&sources, SourceValue::Null, false);
    let complete = empty(&sources, SourceValue::Null, true);
    let skipped = empty(&unchecked, SourceValue::Null, false);
    assert!(
        !super::same_nodes(&null, &absent),
        "null differs from absent"
    );
    assert!(!super::same_nodes(&null, &complete), "source completeness");
    assert!(
        !super::same_nodes(&null, &skipped),
        "unassessed differs from unknown"
    );
    let unreadable = empty(&sources, SourceValue::Unreadable, false);
    assert_eq!(
        super::nodes_key(&unreadable),
        None,
        "unreadable cells stay local"
    );
    let mut fault = node(&sources, SourcePayload::Boolean { value: true });
    fault.original_error = Some(Box::new(OriginalValueErrorFacts::InvalidBool {
        byte: sources.value(SourceValue::Present(2), &[], true),
    }));
    assert_eq!(super::nodes_key(&[fault]), None, "decoder facts stay local");
}
