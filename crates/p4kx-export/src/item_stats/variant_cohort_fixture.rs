// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForge, Value};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestType, TestValue};

use super::super::{
    AMMO, AMMO_CONTAINER, ENTITY, FIRST_MAGAZINE, PRIMARY_MAGAZINE_FIELD, SECOND_MAGAZINE,
    TestResult, WEAPON_COMPONENT, ammo, fixture_types, magazine, weapon_at,
};
use crate::item_variant::{self, ItemComponentKey};
use crate::record_fields::component;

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
    let grade = match cohort {
        ComponentCohort::Different => 2,
        ComponentCohort::Matching => 1,
    };
    fixture_types(TestType::WeakPointer(ENTITY.to_owned()))
        .record(candidate(1, "B_Base", FIRST_MAGAZINE, 1))
        .record(candidate(2, "C_Selected", FIRST_MAGAZINE, 1))
        .record(candidate(3, "A_Peer", SECOND_MAGAZINE, grade))
        .record(magazine(FIRST_MAGAZINE, 21))
        .record(magazine(SECOND_MAGAZINE, 22))
        .record(ammo(21, "FixtureAmmoFirst", 100.0))
        .record(ammo(22, "FixtureAmmoSecond", 100.0).with_instance_index(u16::MAX))
}

fn candidate(guid: u128, name: &str, magazine: &str, grade: i32) -> TestRecord {
    weapon_at(
        guid,
        name,
        format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
        TestValue::pointer(magazine),
        grade,
    )
}

fn check_original_operands(bytes: &[u8], cohort: ComponentCohort) -> TestResult {
    let forge = DataForge::open(bytes)?;
    let peer = forge.record(PEER).ok_or("competing Item Record")?.tree()?;
    let peer_key = item_variant::component_key(&peer).ok_or("comparable competing Item")?;
    let selected = item_key(&forge, SELECTED)?;
    assert_eq!(
        item_key(&forge, BASE)?,
        selected,
        "the readable base and selected Item have the same component key"
    );
    assert_eq!(
        peer_key == selected,
        cohort == ComponentCohort::Matching,
        "the two cases isolate the original component key comparison"
    );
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
