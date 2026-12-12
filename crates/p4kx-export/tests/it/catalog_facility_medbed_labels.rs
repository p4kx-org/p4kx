// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogRecordSelection, equipment};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestType, TestValue};

use super::fixture;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

const REGIONS: [&str; 6] = [
    "headInjuries",
    "torsoInjuries",
    "leftArmInjuries",
    "rightArmInjuries",
    "leftLegInjuries",
    "rightLegInjuries",
];
const SEVERITIES: [&str; 3] = ["injuryName", "majorInjuryName", "deadlyInjuryName"];

fn distinct_labels() -> DataForgeBuilder {
    let mut injury = TestStruct::new(fixture::INJURY_NAMES);
    for severity in SEVERITIES {
        injury = injury.field(severity, TestType::Locale);
    }
    let mut surgery = TestStruct::new(fixture::SURGERY_NAMES);
    let mut labels = TestInstance::new(fixture::SURGERY_NAMES);
    for region in REGIONS {
        surgery = surgery.field(region, TestType::Class(fixture::INJURY_NAMES.to_owned()));
        let mut names = TestInstance::new(fixture::INJURY_NAMES);
        for severity in SEVERITIES {
            names = names.value(severity, TestValue::text(format!("@{region}_{severity}")));
        }
        labels = labels.value(region, TestValue::Struct(names));
    }
    let component =
        TestInstance::new(fixture::COMPONENT).value("surgeryNames", TestValue::Struct(labels));
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(injury)
        .structure(surgery)
        .structure(
            TestStruct::new(fixture::COMPONENT)
                .parent("DataForgeComponentParams")
                .field(
                    "surgeryNames",
                    TestType::Class(fixture::SURGERY_NAMES.to_owned()),
                ),
        )
        .record(
            TestEntity::new(
                fixture::OWNER,
                "FixtureInjuryLabels",
                "libs/foundry/records/entities/scitem/fixture/injury_labels.xml",
            )
            .attach_type("Misc")
            .component(TestValue::Struct(component))
            .record(),
        )
}

#[test]
fn every_injury_accessor_resolves_its_own_authored_key() -> TestResult {
    let (_folder, archive) = common::open(&distinct_labels(), DcbOrigin::Encrypted)?;
    equipment::with_facilities(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [owner] = snapshot.rows() else {
                return Err("one injury label owner".into());
            };
            let [bed] = owner.facilities.as_slice() else {
                return Err("one Medical Bed".into());
            };
            let labels = bed
                .surgery_names()
                .and_then(|field| field.value())
                .ok_or("surgery names")?;
            let regions = [
                labels.head(),
                labels.torso(),
                labels.left_arm(),
                labels.right_arm(),
                labels.left_leg(),
                labels.right_leg(),
            ];
            assert_eq!(
                snapshot.game_texts().len(),
                REGIONS.len() * SEVERITIES.len(),
                "each injury has a distinct key"
            );
            for (region, field) in REGIONS.into_iter().zip(regions) {
                let names = field.value().ok_or(region)?;
                let severities = [names.injury(), names.major(), names.deadly()];
                for (severity, label) in SEVERITIES.into_iter().zip(severities) {
                    let reference = label.value().ok_or(severity)?;
                    let text = snapshot.game_text(reference).ok_or("missing injury text")?;
                    let expected = format!("@{region}_{severity}");
                    assert_eq!(
                        text.key().value().copied(),
                        Some(expected.as_str()),
                        "wrong label for {region}.{severity}"
                    );
                }
            }
            Ok(())
        },
    )?
}
