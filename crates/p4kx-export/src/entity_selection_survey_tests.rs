// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForge, SourceUseRole};
use p4kx_testkit::{DataForgeBuilder, TestEntity};

use super::{HeaderSurvey, RecordHeaderField, RecordHeaderInput, Selected};
use crate::Kind;

#[test]
fn variant_surveys_clear_header_inputs_between_physical_records()
-> Result<(), Box<dyn std::error::Error>> {
    let item = TestEntity::new(
        1,
        "Fixture_Item",
        "libs/foundry/records/entities/scitem/fixture/item.xml",
    );
    let ship = TestEntity::new(
        2,
        "Fixture_Ship",
        "libs/foundry/records/entities/spaceships/ship.xml",
    );
    let bytes = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(item.record())
        .record(ship.record())
        .build();
    let forge = DataForge::open(&bytes)?;
    let mut headers = HeaderSurvey::default();
    for (index, family) in [(0, Kind::Items), (1, Kind::Ships)] {
        let record = forge.record(index).ok_or("physical owner")?;
        let header = headers.read(&record, family);
        assert_eq!(
            header.selection?,
            Some(Selected::Entity(family)),
            "admitted owner"
        );
        assert!(
            matches!(
                header.uses,
                [
                    (RecordHeaderInput::NormalizedPath, SourceUseRole::Selector),
                    (
                        RecordHeaderInput::Field(RecordHeaderField::SourceType),
                        SourceUseRole::Selector
                    ),
                    (
                        RecordHeaderInput::Field(RecordHeaderField::RecordName),
                        SourceUseRole::Selector
                    ),
                ]
            ),
            "all observed inputs retain their original order"
        );
        let other = forge.record(1 - index).ok_or("unrelated owner")?;
        let exclusion = headers.read(&other, family);
        assert_eq!(exclusion.selection?, None, "foreign family");
        assert!(
            matches!(
                exclusion.uses,
                [(RecordHeaderInput::NormalizedPath, SourceUseRole::Selector)]
            ),
            "no type or name is carried over from a previous Record"
        );
    }
    Ok(())
}
