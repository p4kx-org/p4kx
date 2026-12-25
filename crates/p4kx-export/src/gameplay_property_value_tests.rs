// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, EvidenceMode, SourceUses, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_v3::gameplay_property_catalog::DisplayTransformationPayload;
use crate::options::CatalogStage;
use crate::record_observation::RecordObservation;
use crate::texts::Texts;
use crate::variants::observation::Observer;
use crate::{CatalogError, Kind};

const PROPERTY: &str = "CraftingGameplayPropertyDef";
const OVERRIDE: &str = "CraftingPropertyNameOverride";
const SEQUENCE: &str = "CraftingDisplayTransformation_Sequence";

fn fixture() -> Vec<u8> {
    let entry = |name| TestValue::Struct(TestInstance::new(OVERRIDE).value("propertyName", name));
    let sequence =
        TestInstance::new(SEQUENCE).value("transformations", TestValue::Array(Vec::new()));
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(PROPERTY)
                .array("nameOverrides", TestType::Class(OVERRIDE.to_owned()))
                .field(
                    "displayTransformation",
                    TestType::StrongPointer(SEQUENCE.to_owned()),
                )
                .field("unused", TestType::Bool),
        )
        .structure(TestStruct::new(OVERRIDE).field("propertyName", TestType::Bool))
        .structure(TestStruct::new(SEQUENCE).array("transformations", TestType::Bool))
        .record(
            TestRecord::new(1, PROPERTY, "CraftingGameplayPropertyDef.Test", "test.xml")
                .tag("Fixture")
                .value(
                    "nameOverrides",
                    TestValue::Array(vec![
                        entry(TestValue::Raw(vec![2])),
                        entry(TestValue::Bool(true)),
                    ]),
                )
                .value("displayTransformation", TestValue::Struct(sequence))
                .value("unused", TestValue::Bool(false)),
        )
        .build()
}

fn check_fields(fields: &super::GameplayPropertyFields<'_>) -> TestResult {
    let entries = fields.name_overrides.value().ok_or("override slots")?;
    let [first, second] = entries.as_slice() else {
        return Err("two retained overrides".into());
    };
    for (slot, expected) in [
        (first, SourceValueState::Unreadable),
        (second, SourceValueState::Invalid),
    ] {
        let entry = slot.value().ok_or("override")?;
        let payload = entry.payload.value().ok_or("override fields")?;
        assert_eq!(payload.property_name.state(), expected, "override name");
    }
    let display = fields.display_transformation.value().ok_or("sequence")?;
    let [node] = display.nodes.as_slice() else {
        return Err("one sequence node".into());
    };
    let Some(DisplayTransformationPayload::Sequence { transformations }) = node.payload.value()
    else {
        return Err("retained sequence payload".into());
    };
    assert_eq!(
        transformations.value().map(Vec::len),
        Some(0),
        "retained empty array"
    );
    Ok(())
}

#[test]
fn values_skip_the_original_walk_and_notes_but_keep_malformed_override_attempts() -> TestResult {
    let bytes = fixture();
    let observer = Observer::default();
    let stage = CatalogStage::ExportHealth;
    for mode in [EvidenceMode::ValuesOnly, EvidenceMode::Checked] {
        let uses = SourceUses::for_field_projection(mode);
        test_support::with_sources(&bytes, &[], Some(uses), |forge, input, sources| {
            let texts = Texts::parse(sources)?;
            let record = forge.record(0).ok_or("gameplay property")?;
            let tree = record.tree()?;
            let origins = input.origins();
            let registry = CatalogTextRegistry::default();
            let projection =
                CatalogProjection::new(&texts, input, &registry).for_kind(Kind::GameplayProperties);
            let admission = RecordObservation::project(input, &record)?;
            let before = origins.uses.registered_use_count()?;
            let _ = observer.phase(stage);
            let decoded = super::read(&tree, &projection, &admission, None)?;
            let reads = observer.phase(stage).ok_or("property survey")?.reads;
            check_fields(&decoded.value.fields)?;
            if input.collects_evidence() {
                assert_eq!(reads.walks, 1, "checked original inventory");
                assert_eq!(
                    decoded.notes.len(),
                    4,
                    "unused field, declaration and two bad names"
                );
            } else {
                assert_eq!(reads.walks, 0, "values use the admitted tree directly");
                assert!(decoded.notes.is_empty(), "no optional field notes");
                assert_eq!(
                    origins.uses.registered_use_count()?,
                    before + 1,
                    "one malformed Bool attempt"
                );
                let cancel = CancelToken::new();
                cancel.cancel();
                assert!(
                    matches!(
                        super::read(&tree, &projection, &admission, Some(&cancel)),
                        Err(CatalogError::Cancelled)
                    ),
                    "cancelled field projection"
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}
