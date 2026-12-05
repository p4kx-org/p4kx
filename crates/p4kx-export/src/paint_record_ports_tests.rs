// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, FieldOrigin, SourceInventory, SourceLocation, SourcedValue, Value};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestPort, entity_schema,
};

use super::{ATTACHABLE_COMPONENT, Observer, PORT_COMPONENT, PaintPort};
use crate::CatalogError;
use crate::build::original_input::test_support;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact, OriginalValuePart};
use crate::catalog_v3::authored_fields::ship_source_read;
use crate::paint_port::RecordPaintPort;
use crate::record_fields::{component, elements};
use crate::record_observation::RecordObservation;
use crate::texts::TextSources;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn original_ship_read_visits_distinct_eligible_ports_with_shared_basis() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let texts = TextSources::read_languages(&archive, &[])?;
    test_support::with_archive_projection(&archive, &texts, |forge, projection| -> TestResult {
        let projection = &projection.for_kind(crate::Kind::Ships);
        let record = forge.records().next().ok_or("physical Ship record")?;
        let tree = record.tree()?;
        let input = projection.original();
        let admission = RecordObservation::capture(input, &record)?;
        let mut ports = Vec::new();
        let mut tags = None;
        let source = ship_source_read::read_with_record_paint(
            &tree,
            projection,
            &admission,
            None,
            Some(&mut Observer {
                port: &mut |ordinal, port, origin| {
                    ports.push(RecordPaintPort {
                        ordinal,
                        value: port,
                        origin,
                    });
                    Ok(())
                },
                ship_tags: &mut |value| {
                    assert!(
                        tags.replace(value).is_none(),
                        "one fallback tag input per ship"
                    );
                    Ok(())
                },
            }),
        )?;
        assert_eq!(
            source.header.record_index().value(),
            Some(&record.index()),
            "the callback belongs to the actual selected physical Ship"
        );
        let [first, second] = check_port_values(&ports)?;
        let inventory = input
            .origins()
            .uses
            .finish_with(|| Ok::<_, CatalogError>(()))?;
        let scope = input.record_scope(&record, &tree)?;
        let fields = OriginalFlowFields::read(&scope, None)?;
        check_origins(&inventory, &fields, first, second)?;
        let tags = tags.ok_or("authoritative fallback tag input")?;
        check_fallback_origin(&inventory, &fields, &tags, first)
    })
}

fn check_port_values(ports: &[RecordPaintPort]) -> TestResult<[&FieldOrigin; 2]> {
    let [first, second] = ports else {
        return Err("two eligible paint ports with distinct physical ordinals".into());
    };
    assert_eq!(
        (first.ordinal, second.ordinal),
        (0, 2),
        "the middle non-Paint port retains its raw array position"
    );
    let expected = PaintPort::new(Some("Fixture"), Some("Required"));
    assert_eq!(
        first.value, expected,
        "the first original value is preserved"
    );
    assert_eq!(
        second.value, expected,
        "duplicate values have their own occurrences"
    );
    Ok([&first.origin, &second.origin])
}

fn check_fallback_origin(
    inventory: &SourceInventory,
    fields: &OriginalFlowFields<'_, '_, '_>,
    tags: &SourcedValue<Vec<String>>,
    port: &FieldOrigin,
) -> TestResult {
    assert_eq!(
        tags.value().ok_or("present tags")?,
        &["fallback", "ship_tag"],
        "fallback tags are normalized for matching"
    );
    let tags = tags.origin();
    let attachment = component(fields.scope().tree(), ATTACHABLE_COMPONENT)
        .ok_or("selected ship attachment component")?;
    let owner = fields
        .owner_of(attachment)?
        .ok_or("original attachment owner")?;
    let definition = field(fields, owner, "AttachDef")?;
    let value = field(fields, definition, "Tags")?.location(OriginalValuePart::Value);
    assert!(
        tags.source_set_complete(),
        "selected fallback facts are readable"
    );
    assert_eq!(
        tags.contains_encrypted_source(),
        Some(true),
        "the DCB is encrypted"
    );
    assert!(
        contributes(inventory, tags, &value),
        "the original tag value contributes"
    );
    assert!(
        !contributes(inventory, port, &value),
        "port evidence excludes fallback tags"
    );
    assert!(
        !contributes(inventory, tags, &expected_inputs(fields)?.first_tag),
        "fallback evidence excludes port tags"
    );
    Ok(())
}

fn check_origins(
    inventory: &SourceInventory,
    fields: &OriginalFlowFields<'_, '_, '_>,
    first: &FieldOrigin,
    second: &FieldOrigin,
) -> TestResult {
    let inputs = expected_inputs(fields)?;
    for origin in [first, second] {
        assert!(
            origin.source_set_complete(),
            "every consulted source is readable"
        );
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(true),
            "each port derives from the encrypted DCB"
        );
        for location in &inputs.basis {
            assert!(
                contributes(inventory, origin, location),
                "common port declaration {location:?}"
            );
        }
    }
    assert!(
        contributes(inventory, first, &inputs.first_tag),
        "first physical port tag"
    );
    assert!(
        !contributes(inventory, second, &inputs.first_tag),
        "a sibling tag is excluded from the second port receipt"
    );
    for location in &inputs.second {
        assert!(
            contributes(inventory, second, location),
            "selected second port input {location:?}"
        );
        assert!(
            !contributes(inventory, first, location),
            "second port input is excluded from the first receipt"
        );
    }
    assert!(
        !contributes(inventory, second, &inputs.suffix),
        "the type suffix after the first positive selector is excluded"
    );
    Ok(())
}

fn contributes(
    inventory: &SourceInventory,
    origin: &FieldOrigin,
    location: &SourceLocation,
) -> bool {
    inventory
        .iter_uses()
        .any(|used| used.location() == location && origin.source_uses_refs().contains(used.id()))
}

struct ExpectedInputs {
    basis: [SourceLocation; 2],
    first_tag: SourceLocation,
    second: [SourceLocation; 5],
    suffix: SourceLocation,
}

fn expected_inputs(fields: &OriginalFlowFields<'_, '_, '_>) -> TestResult<ExpectedInputs> {
    let tree = fields.scope().tree();
    let container = component(tree, PORT_COMPONENT).ok_or("original port container")?;
    let [first, _, second] = elements(Some(container), "Ports") else {
        return Err("three physical port occurrences".into());
    };
    let ports = field(
        fields,
        fields.owner_of(container)?.ok_or("component fact")?,
        "Ports",
    )?;
    let first = fields.fact(first)?;
    let second = fields.fact(second)?;
    let Value::Array(types) = field(fields, second, "Types")?.value() else {
        return Err("selected port types array".into());
    };
    let [before, winning, suffix] = types.as_ref() else {
        return Err("three physical type occurrences".into());
    };
    let offered = field(fields, second, "PortTags")?;
    let required = field(fields, second, "RequiredPortTags")?;
    let value = OriginalValuePart::Value;
    let name = OriginalValuePart::FieldName;
    Ok(ExpectedInputs {
        basis: [ports.location(name), ports.location(value)],
        first_tag: field(fields, first, "PortTags")?.location(value),
        second: [
            field(fields, fields.fact(before)?, "Type")?.location(value),
            field(fields, fields.fact(winning)?, "Type")?.location(value),
            offered.location(name),
            offered.location(value),
            required.location(value),
        ],
        suffix: field(fields, fields.fact(suffix)?, "Type")?.location(value),
    })
}

fn field<'fields, 'scope, 'read, 'source>(
    fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    parent: &OriginalValueFact<'scope, 'read, 'source>,
    name: &str,
) -> TestResult<&'fields OriginalValueFact<'scope, 'read, 'source>> {
    Ok(fields.field(Some(parent), name)?.ok_or("authored field")?.1)
}

fn database() -> Vec<u8> {
    let paint = |name| {
        TestPort::new(name)
            .item_type("Cargo", [] as [&str; 0])
            .item_type("pAiNtS", [] as [&str; 0])
            .item_type("WeaponGun", [] as [&str; 0])
            .tags("Fixture", "Required")
    };
    let owner = TestEntity::new(
        1,
        "fixture_owner",
        "libs/foundry/records/entities/spaceships/fixture_owner.xml",
    )
    .tags("FalLBack SHIP_Tag")
    .port(paint("first"))
    .port(TestPort::new("gun").item_type("WeaponGun", [] as [&str; 0]))
    .port(paint("second"));
    entity_schema(DataForgeBuilder::new().version(8))
        .record(owner.record())
        .build()
}
