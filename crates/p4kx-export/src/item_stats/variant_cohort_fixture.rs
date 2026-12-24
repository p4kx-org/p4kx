// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForge, Value, ValueError};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::super::{
    AMMO, AMMO_CONTAINER, COMPONENT, ENTITY, FIRST_MAGAZINE, MISSING_AMMO, PRIMARY_MAGAZINE_FIELD,
    SECOND_MAGAZINE, TestResult, WEAPON_COMPONENT, ammo, fixture_types, item_at, magazine,
    weapon_at,
};
use crate::item_stats::gear::{ARMOR_COMPONENT, ARMOR_LINK, RESISTANCE_MACRO};
use crate::item_variant::{self, ItemComponentKey};
use crate::record_fields::{component, structure};

pub(super) const BASE: u32 = 0;
pub(super) const SELECTED: u32 = 1;
const PEER: u32 = 2;
const UNREADABLE_MAGAZINE: u32 = 4;
pub(super) const UNREADABLE_AMMO: u32 = 6;
const AMMO_FIELD: &str = "ammoParamsRecord";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ComponentCohort {
    Different,
    Matching,
}

impl ComponentCohort {
    const fn peer_grade(self) -> i32 {
        match self {
            Self::Different => 2,
            Self::Matching => 1,
        }
    }
}

pub(super) fn open_selected_group() -> Result<(tempfile::TempDir, Archive), Box<dyn Error>> {
    let bytes = fixture_types(TestType::WeakPointer(ENTITY.to_owned()))
        .record(candidate(1, "Z_First", FIRST_MAGAZINE, 1))
        .record(candidate(2, "B_Selected", FIRST_MAGAZINE, 1))
        .record(candidate(3, "A_Winner", FIRST_MAGAZINE, 1))
        .record(candidate(4, "D_Singleton", FIRST_MAGAZINE, 2))
        .record(magazine(FIRST_MAGAZINE, 21))
        .record(ammo(21, "FixtureAmmoFirst", 100.0))
        .build();
    open_fixture(bytes)
}

pub(super) fn batch_records() -> Vec<u8> {
    let mut builder = cohort_builder(ComponentCohort::Matching);
    for ordinal in 0_u128..64 {
        builder = builder.record(candidate(
            100 + ordinal,
            &format!("Z_Extra_{ordinal}"),
            FIRST_MAGAZINE,
            2,
        ));
    }
    builder.build()
}

pub(super) fn open_cohort(
    cohort: ComponentCohort,
) -> Result<(tempfile::TempDir, Archive), Box<dyn Error>> {
    let bytes = cohort_builder(cohort).build();
    check_original_operands(&bytes, cohort)?;
    open_fixture(bytes)
}

fn open_fixture(bytes: Vec<u8>) -> Result<(tempfile::TempDir, Archive), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::v2()
        .entry(TestEntry::stored("Data/Game2.dcb", bytes).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok((folder, archive))
}

fn cohort_builder(cohort: ComponentCohort) -> DataForgeBuilder {
    fixture_types(TestType::WeakPointer(ENTITY.to_owned()))
        .record(candidate(1, "B_Base", FIRST_MAGAZINE, 1))
        .record(candidate(2, "C_Selected", FIRST_MAGAZINE, 1))
        .record(candidate(3, "A_Peer", SECOND_MAGAZINE, cohort.peer_grade()))
        .record(magazine(FIRST_MAGAZINE, 21))
        .record(magazine(SECOND_MAGAZINE, 22))
        .record(ammo(21, "FixtureAmmoFirst", 100.0))
        .record(ammo(22, "FixtureAmmoSecond", 100.0).with_instance_index(u16::MAX))
}

fn candidate(guid: u128, name: &str, magazine: &str, grade: i32) -> TestRecord {
    weapon_at(
        guid,
        name,
        item_path(name),
        TestValue::pointer(magazine),
        grade,
    )
}

fn item_path(name: &str) -> String {
    format!("libs/foundry/records/entities/scitem/fixture/{name}.xml")
}

fn check_cohort(forge: &DataForge<'_>, cohort: ComponentCohort) -> TestResult {
    let peer_key = item_key(forge, PEER)?;
    let selected = item_key(forge, SELECTED)?;
    assert_eq!(
        item_key(forge, BASE)?,
        selected,
        "the readable base and selected Item have the same component key"
    );
    assert_eq!(
        peer_key == selected,
        cohort == ComponentCohort::Matching,
        "the two cases isolate the original component key comparison"
    );
    Ok(())
}

fn check_original_operands(bytes: &[u8], cohort: ComponentCohort) -> TestResult {
    let forge = DataForge::open(bytes)?;
    check_cohort(&forge, cohort)?;
    let peer = forge.record(PEER).ok_or("competing Item Record")?.tree()?;
    assert_target(
        component(&peer, WEAPON_COMPONENT).and_then(|weapon| weapon.field(PRIMARY_MAGAZINE_FIELD)),
        UNREADABLE_MAGAZINE,
    )?;
    let magazine = forge
        .record(UNREADABLE_MAGAZINE)
        .ok_or("competing Magazine Record")?
        .tree()?;
    assert_target(
        component(&magazine, AMMO_CONTAINER).and_then(|container| container.field(AMMO_FIELD)),
        UNREADABLE_AMMO,
    )?;
    let ammo = forge
        .record(UNREADABLE_AMMO)
        .ok_or("original Ammo Record")?;
    assert_eq!(
        ammo.type_name()?,
        AMMO,
        "the physical target is accepted by the stat selector"
    );
    assert!(
        ammo.tree().is_err(),
        "the original Ammo body cannot be read"
    );
    Ok(())
}

pub(super) fn open_dangling_ammo() -> Result<(tempfile::TempDir, Archive), Box<dyn Error>> {
    let bytes = fixture_types(TestType::WeakPointer(ENTITY.to_owned()))
        .record(candidate(1, "B_Base", FIRST_MAGAZINE, 1))
        .record(candidate(2, "C_Selected", FIRST_MAGAZINE, 1))
        .record(magazine(FIRST_MAGAZINE, MISSING_AMMO))
        .build();
    {
        let forge = DataForge::open(&bytes)?;
        let linked = forge.record(2).ok_or("linked Magazine")?.tree()?;
        assert!(
            matches!(
                component(&linked, AMMO_CONTAINER)
                    .and_then(|container| container.field(AMMO_FIELD)),
                Some(Value::Error(ValueError::DanglingReference { .. }))
            ),
            "the linked Magazine has a missing ammunition GUID"
        );
    }
    open_fixture(bytes)
}

const MELEE: &str = "IgnoreMeleeDamage";
const INVALID_BOOL: u8 = 2;

fn check_armor_aliases(forge: &DataForge<'_>, selected: u32, competing: u32) -> TestResult {
    let readable = forge.record(selected).ok_or("selected Armor macro")?;
    let broken = forge.record(competing).ok_or("competing Armor macro")?;
    assert_eq!(
        readable.guid(),
        broken.guid(),
        "physical aliases share a GUID"
    );
    let broken = broken.tree()?;
    assert!(
        matches!(
            structure(Some(broken.root()), ARMOR_LINK).and_then(|root| root.field(MELEE)),
            Some(Value::Error(ValueError::InvalidBool { byte: INVALID_BOOL }))
        ),
        "the competing macro has an unreadable nested field"
    );
    Ok(())
}

pub(super) fn open_armor(
    cohort: ComponentCohort,
) -> Result<(tempfile::TempDir, Archive), Box<dyn Error>> {
    const FIRST: &str = "FixtureResistanceFirst";
    const SECOND: &str = "FixtureResistanceSecond";
    const RESISTANCE: &str = "FixtureDamageResistance";
    const MACRO_GUID: u128 = 33;
    const READABLE_MACRO: u32 = 3;
    const BROKEN_MACRO: u32 = 4;
    let armor = |guid, name: &str, target: &str, grade| {
        let suit = TestInstance::new(ARMOR_COMPONENT).value(ARMOR_LINK, TestValue::pointer(target));
        item_at(guid, name, item_path(name), "Armor", grade, suit)
    };
    let resistance = |name: &str, melee| {
        TestRecord::new(
            MACRO_GUID,
            RESISTANCE_MACRO,
            name,
            format!("fixture/{name}.xml"),
        )
        .value(
            ARMOR_LINK,
            TestValue::Struct(TestInstance::new(RESISTANCE).value(MELEE, melee)),
        )
    };
    let bytes = fixture_types(TestType::Reference)
        .structure(TestStruct::new(ARMOR_COMPONENT).parent(COMPONENT).field(
            ARMOR_LINK,
            TestType::WeakPointer(RESISTANCE_MACRO.to_owned()),
        ))
        .structure(
            TestStruct::new(RESISTANCE_MACRO)
                .field(ARMOR_LINK, TestType::Class(RESISTANCE.to_owned())),
        )
        .structure(TestStruct::new(RESISTANCE).field(MELEE, TestType::Bool))
        .record(armor(1, "B_Base", FIRST, 1))
        .record(armor(2, "C_Selected", FIRST, 1))
        .record(armor(3, "A_Peer", SECOND, cohort.peer_grade()))
        .record(resistance(FIRST, TestValue::Bool(true)))
        .record(resistance(SECOND, TestValue::Raw(vec![INVALID_BOOL])))
        .build();
    {
        let forge = DataForge::open(&bytes)?;
        check_cohort(&forge, cohort)?;
        for (index, target) in [(SELECTED, READABLE_MACRO), (PEER, BROKEN_MACRO)] {
            let tree = forge.record(index).ok_or("Armor Item")?.tree()?;
            assert_target(
                component(&tree, ARMOR_COMPONENT).and_then(|suit| suit.field(ARMOR_LINK)),
                target,
            )?;
        }
        check_armor_aliases(&forge, READABLE_MACRO, BROKEN_MACRO)?;
    }
    open_fixture(bytes)
}

pub(super) fn item_key<'source>(
    forge: &'source DataForge<'source>,
    index: u32,
) -> Result<ItemComponentKey<'source>, Box<dyn Error>> {
    let tree = forge.record(index).ok_or("fixture Item Record")?.tree()?;
    item_variant::component_key(&tree).ok_or_else(|| "comparable fixture Item components".into())
}

fn assert_target(value: Option<&Value<'_>>, index: u32) -> TestResult {
    let Some(Value::Reference(reference)) = value else {
        return Err("the original linked stat target decodes as a reference".into());
    };
    assert_eq!(
        reference.original_target().record_index(),
        index,
        "the authored physical link reaches the exact competing operand"
    );
    Ok(())
}
