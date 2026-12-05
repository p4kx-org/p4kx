// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Exercise borrowed equip and clothing views on independently authored declarations.

use p4kx_export::catalog_queries::{
    AuthoredField, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    SourceNode, SourceWeakReference, SourceWeakTarget,
};
use p4kx_extraction::{DataForgeEntry, SourceValueState, Step};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use crate::commodity_v3_fixture::{self, DcbOrigin, TestResult};

const ENTITY: &str = "EntityClassDefinition";
const BASE: &str = "FixtureComponent";
const CARRY: &str = "SEntityComponentCarryableParams";
const STATES: &str = "FixtureStates";
const TARGET: &str = "FixtureTarget";
const CLOTHING: &str = "SCItemClothingParams";
const KIND: &str = "ClothingType";
const HEAD: &str = "ClothingTypeHeadWear";
const SELECT: CatalogRecordSelection = CatalogRecordSelection::RecordIndex(0);

#[test]
fn carryable_links_distinguish_target_null_and_unreadable() -> TestResult {
    use p4kx_export::catalog_queries::equipment::resource_topology::PowerPoolField::Present;

    let database = carryable_database();
    with_session(&database, DcbOrigin::Encrypted, |session| {
        session.with_interactions(SELECT, None, |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("one carryable row".into());
            };
            let equip = row.carryable_equip().ok_or("carryable view")?;
            let states = equip.states().into_value().ok_or("state parent")?;
            let state = states.equipped_to_suit_state();
            assert_eq!(
                state.contains_encrypted_source(),
                Some(true),
                "the original state link inherits encrypted input"
            );
            let Present { value: target, .. } = state else {
                return Err("resolved state".into());
            };
            check_target(target)?;
            let null = equip.equip_to_item_port_interaction();
            assert_eq!(
                null.source_state(),
                Some(SourceValueState::Null),
                "an explicit null survives projection"
            );
            assert_eq!(
                null.contains_encrypted_source(),
                Some(true),
                "a null occurrence retains its marker"
            );
            let bad = equip.off_hand_equip_to_item_port_interaction();
            assert_eq!(
                bad.source_state(),
                Some(SourceValueState::Unreadable),
                "a broken pointer remains unreadable"
            );
            assert!(
                bad.node().and_then(SourceNode::original_error).is_some(),
                "the original decoder error remains available"
            );
            assert_eq!(
                bad.contains_encrypted_source(),
                None,
                "an attempted read alone cannot establish payload encryption"
            );
            Ok(())
        })?
    })
}

#[test]
fn missing_and_wrongly_typed_equip_members_do_not_imply_null() -> TestResult {
    let database = schema()
        .structure(
            TestStruct::new(CARRY)
                .parent(BASE)
                .field("equipToItemportInteraction", TestType::Bool),
        )
        .record(entity(vec![TestInstance::new(CARRY)]));
    with_session(&database, DcbOrigin::Plain, |session| {
        session.with_interactions(SELECT, None, |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("one carryable row".into());
            };
            let equip = row.carryable_equip().ok_or("carryable view")?;
            assert!(
                matches!(equip.states(), AuthoredField::Missing),
                "the state container is undeclared"
            );
            assert!(
                matches!(
                    equip.off_hand_equip_to_item_port_interaction(),
                    AuthoredField::Missing
                ),
                "the off-hand link is undeclared"
            );
            assert!(
                matches!(
                    equip.equip_to_item_port_interaction(),
                    AuthoredField::Unexpected(_)
                ),
                "a boolean cannot serve as a weak link"
            );
            Ok(())
        })?
    })
}

#[test]
fn head_wear_requires_the_concrete_class_and_retains_false() -> TestResult {
    let database = clothing_database();
    with_session(&database, DcbOrigin::Plain, |session| {
        session.with_clothing(SELECT, None, |snapshot| -> TestResult {
            let [head, other, null] = snapshot.rows() else {
                return Err("three clothing components in source order".into());
            };
            let view = head.head_wear().into_value().flatten().ok_or("headwear")?;
            assert_eq!(
                view.hair_tag().into_value(),
                Some("FixtureTag"),
                "the enum option is retained verbatim"
            );
            assert_eq!(
                view.hair_tag().contains_encrypted_source(),
                Some(false),
                "the fixture has plain input"
            );
            assert_eq!(
                view.mask_facial_hair().into_value(),
                Some(false),
                "an explicit false is present"
            );
            assert!(
                matches!(
                    other.head_wear(),
                    AuthoredField::Present { value: None, .. }
                ),
                "a different concrete class has no headwear view"
            );
            assert_eq!(
                null.head_wear().source_state(),
                Some(SourceValueState::Null),
                "a null Type keeps its source state"
            );
            Ok(())
        })?
    })
}

#[test]
fn head_wear_distinguishes_a_missing_tag_from_an_unreadable_parent() -> TestResult {
    let head = TestInstance::new(HEAD).value("maskFacialHair", TestValue::Bool(false));
    let database = clothing_schema(TestStruct::new(KIND)).record(entity(vec![
        TestInstance::new(CLOTHING).value("Type", TestValue::Struct(head)),
        TestInstance::new(CLOTHING).value("Type", TestValue::Raw(vec![0x7f; 8])),
    ]));
    with_session(&database, DcbOrigin::Plain, |session| {
        session.with_clothing(SELECT, None, |snapshot| -> TestResult {
            let [partial, broken] = snapshot.rows() else {
                return Err("two clothing components in source order".into());
            };
            let view = partial
                .head_wear()
                .into_value()
                .flatten()
                .ok_or("headwear")?;
            assert!(
                matches!(view.hair_tag(), AuthoredField::Missing),
                "the concrete class has no hair tag"
            );
            assert_eq!(
                view.mask_facial_hair().into_value(),
                Some(false),
                "a missing sibling leaves the explicit mask readable"
            );

            let AuthoredField::Unavailable(node) = broken.head_wear() else {
                return Err("the invalid Type pointer must retain its source node".into());
            };
            assert_eq!(
                node.value().state(),
                SourceValueState::Unreadable,
                "the broken parent is distinguishable from a null Type"
            );
            assert!(
                node.original_error().is_some(),
                "the decoder failure remains available"
            );
            Ok(())
        })?
    })
}

fn with_session(
    database: &DataForgeBuilder,
    origin: DcbOrigin,
    inspect: impl FnOnce(&CatalogQuerySession<'_>) -> TestResult,
) -> TestResult {
    let (_folder, archive) = commodity_v3_fixture::open(database, origin)?;
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    inspect(&session)
}

fn schema() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(BASE))
        .structure(
            TestStruct::new(ENTITY).array("Components", TestType::StrongPointer(BASE.into())),
        )
}

fn weak() -> TestType {
    TestType::WeakPointer(TARGET.into())
}

fn carryable() -> TestInstance {
    let states =
        TestInstance::new(STATES).value("equippedToSuitState", TestValue::pointer("owned"));
    TestInstance::new(CARRY)
        // The fixture encoder resolves named pointers in value insertion order.
        .value(
            "owned",
            TestValue::Struct(TestInstance::new(TARGET).named("owned")),
        )
        .value("carryableStatesParams", TestValue::Struct(states))
        .value("equipToItemportInteraction", TestValue::Null)
        .value(
            "offHandEquipToItemportInteraction",
            TestValue::Raw(vec![0x7f; 8]),
        )
}

fn entity(components: Vec<TestInstance>) -> TestRecord {
    TestRecord::new(
        1,
        ENTITY,
        "EntityClassDefinition.Fixture",
        "libs/foundry/records/entities/scitem/fixture/equipment.xml",
    )
    .value(
        "Components",
        TestValue::Array(components.into_iter().map(TestValue::Struct).collect()),
    )
}

fn check_target(target: &SourceWeakReference<'_>) -> TestResult {
    assert_eq!(
        target.target_record_index().value(),
        Some(&0),
        "the instance belongs to the selected physical owner"
    );
    assert!(
        matches!(target.target(), SourceWeakTarget::Instance { .. }),
        "the target is an owned instance"
    );
    assert_eq!(
        target.instance_steps().ok_or("instance position")?,
        [
            Step::Field("Components"),
            Step::Element(0),
            Step::Field("owned")
        ],
        "the pointer reaches the exact component and member"
    );
    Ok(())
}

fn clothing_schema(kind: TestStruct) -> DataForgeBuilder {
    schema()
        .structure(
            TestStruct::new(CLOTHING)
                .parent(BASE)
                .field("Type", TestType::StrongPointer(KIND.into())),
        )
        .structure(kind)
        .structure(
            TestStruct::new(HEAD)
                .parent(KIND)
                .field("maskFacialHair", TestType::Bool),
        )
}

fn clothing_database() -> DataForgeBuilder {
    let head = TestInstance::new(HEAD)
        .value("HairTag", TestValue::text("FixtureTag"))
        .value("maskFacialHair", TestValue::Bool(false));
    let kind = TestStruct::new(KIND).field("HairTag", TestType::Enum("FixtureHair".into()));
    clothing_schema(kind)
        .enumeration("FixtureHair", ["FixtureTag"])
        .record(entity(vec![
            TestInstance::new(CLOTHING).value("Type", TestValue::Struct(head)),
            TestInstance::new(CLOTHING).value(
                "Type",
                TestValue::Struct(
                    TestInstance::new(KIND).value("HairTag", TestValue::text("FixtureTag")),
                ),
            ),
            TestInstance::new(CLOTHING).value("Type", TestValue::Null),
        ]))
}

fn carryable_database() -> DataForgeBuilder {
    schema()
        .structure(TestStruct::new(TARGET).field("flag", TestType::Bool))
        .structure(TestStruct::new(STATES).field("equippedToSuitState", weak()))
        .structure(
            TestStruct::new(CARRY)
                .parent(BASE)
                .field("carryableStatesParams", TestType::Class(STATES.into()))
                .field("equipToItemportInteraction", weak())
                .field("offHandEquipToItemportInteraction", weak())
                .field("owned", TestType::StrongPointer(TARGET.into())),
        )
        .record(entity(vec![carryable()]))
}
