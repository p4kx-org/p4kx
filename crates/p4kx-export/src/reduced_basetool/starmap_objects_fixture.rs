// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

const OBJECT: &str = "StarMapObject";
const TYPE: &str = "StarMapObjectType";
const AMENITY: &str = "StarMapAmenityTypeEntry";
const JURISDICTION: &str = "Jurisdiction";
const LEGACY_FACTION: &str = "Faction_LEGACY";
const TRAVEL: &str = "StarMapQuantumTravelDataParams";
const CHILD: u128 = 0x1177_9150;
const OBJECT_TYPE: u128 = 0x1177_9151;
const MEDICAL: u128 = 0x1177_9152;
const LAW: u128 = 0x1177_9153;
const AFFILIATION: u128 = 0x1177_9154;
const PARENT: u128 = 0x1177_9155;
const UNNAMED_LAW: u128 = 0x1177_9156;
const UNUSED_LAW: u128 = 0x1177_9157;
const ICON: &str = "NavPointIconEnum";

pub(in crate::reduced_basetool) const KNOWN_ICON: &str = "Station";
pub(super) const FUTURE_ICON: &str = "FixtureFutureNavIcon";

/// Whether the object declaration of the fixture has a navigation icon.
#[derive(Clone, Copy)]
pub(in crate::reduced_basetool) enum NavIcon {
    Declared,
    Undeclared,
}

pub(in crate::reduced_basetool) fn database(nav_icon: NavIcon) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .enumeration(ICON, [KNOWN_ICON, FUTURE_ICON])
        .structure(object_schema(nav_icon))
        .structure(TestStruct::new(TYPE).field("name", TestType::String))
        .structure(TestStruct::new(AMENITY).field("name", TestType::String))
        .structure(
            TestStruct::new(JURISDICTION)
                .field("name", TestType::Locale)
                .field("baseFine", TestType::Int32),
        )
        .structure(TestStruct::new(LEGACY_FACTION))
        .structure(
            TestStruct::new(TRAVEL)
                .field("obstructionRadius", TestType::Single)
                .field("arrivalRadius", TestType::Single)
                .field("adoptionRadius", TestType::Single)
                .field("arrivalPointDetectionOffset", TestType::Single),
        )
        .record(with_icon(child(), nav_icon, FUTURE_ICON))
        .record(named(OBJECT_TYPE, TYPE, "FixtureType").value("name", TestValue::text("Type")))
        .record(named(MEDICAL, AMENITY, "FixtureMedical").value("name", TestValue::text("Medical")))
        .record(jurisdiction(LAW, "FixtureLaw", "@fixture_law"))
        .record(named(AFFILIATION, LEGACY_FACTION, "FixtureAffiliation"))
        .record(with_icon(parent(), nav_icon, KNOWN_ICON))
        .record(jurisdiction(UNNAMED_LAW, "FixtureUnnamedLaw", ""))
        .record(jurisdiction(
            UNUSED_LAW,
            "FixtureUnusedLaw",
            "@fixture_unused_law",
        ))
}

fn object_schema(nav_icon: NavIcon) -> TestStruct {
    let object = TestStruct::new(OBJECT)
        .field("name", TestType::Locale)
        .field("description", TestType::Locale)
        .field("callout1", TestType::Locale)
        .field("size", TestType::Double)
        .field("minimumDisplaySize", TestType::Single)
        .field("type", reference(TYPE))
        .field("parent", reference(OBJECT))
        .array("amenities", reference(AMENITY))
        .field("jurisdiction", reference(JURISDICTION))
        .field("affiliation", reference(LEGACY_FACTION))
        .field("hideInStarmap", TestType::Bool)
        .field("hideInWorld", TestType::Bool)
        .field("blockTravel", TestType::Bool)
        .field(
            "quantumTravelData",
            TestType::StrongPointer(TRAVEL.to_owned()),
        );
    match nav_icon {
        NavIcon::Declared => object.field("navIcon", TestType::Enum(ICON.to_owned())),
        NavIcon::Undeclared => object,
    }
}

fn with_icon(record: TestRecord, nav_icon: NavIcon, label: &str) -> TestRecord {
    match nav_icon {
        NavIcon::Declared => record.value("navIcon", TestValue::text(label)),
        NavIcon::Undeclared => record,
    }
}

fn parent() -> TestRecord {
    object(PARENT, "FixtureParent")
        .value("name", TestValue::text("@fixture_object_parent"))
        .value("size", TestValue::Double(f64::NEG_INFINITY))
        .value("jurisdiction", TestValue::Reference(LAW))
        .value("quantumTravelData", TestValue::Null)
}

fn child() -> TestRecord {
    object(CHILD, "FixtureChild")
        .value("name", TestValue::text("@fixture_object_child"))
        .value(
            "description",
            TestValue::text("@fixture_object_description"),
        )
        .value(
            "callout1",
            TestValue::text("@fixture_unused_object_callout"),
        )
        .value("size", TestValue::Double(-0.0))
        .value("minimumDisplaySize", TestValue::Single(10.0))
        .value("type", TestValue::Reference(OBJECT_TYPE))
        .value("parent", TestValue::Reference(PARENT))
        .value(
            "amenities",
            TestValue::Array(vec![
                TestValue::Reference(MEDICAL),
                TestValue::Null,
                TestValue::Reference(MEDICAL),
            ]),
        )
        .value("jurisdiction", TestValue::Reference(LAW))
        .value("affiliation", TestValue::Reference(AFFILIATION))
        .value("hideInStarmap", TestValue::Bool(true))
        .value("hideInWorld", TestValue::Bool(false))
        .value("blockTravel", TestValue::Bool(true))
        .value(
            "quantumTravelData",
            TestValue::Struct(
                TestInstance::new(TRAVEL)
                    .value("obstructionRadius", TestValue::Single(20.5))
                    .value("arrivalRadius", TestValue::Single(5.0))
                    .value("adoptionRadius", TestValue::Single(f32::INFINITY))
                    .value("arrivalPointDetectionOffset", TestValue::Single(0.125)),
            ),
        )
}

pub(in crate::reduced_basetool) fn object(id: u128, name: &str) -> TestRecord {
    TestRecord::new(
        id,
        OBJECT,
        format!("{OBJECT}.{name}"),
        format!("libs/foundry/records/starmap/pu/system/{name}.xml"),
    )
}

pub(in crate::reduced_basetool) fn jurisdiction(id: u128, name: &str, label: &str) -> TestRecord {
    named(id, JURISDICTION, name)
        .value("name", TestValue::text(label))
        .value("baseFine", TestValue::Int32(500))
}

fn named(id: u128, kind: &str, name: &str) -> TestRecord {
    TestRecord::new(
        id,
        kind,
        format!("{kind}.{name}"),
        format!("fixtures/{name}.xml"),
    )
}

fn reference(kind: &str) -> TestType {
    TestType::ReferenceTo(kind.to_owned())
}
