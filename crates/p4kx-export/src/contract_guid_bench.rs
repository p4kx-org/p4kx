// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::Guid;
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::super::ContractQueryCoverage;
use super::{Dependencies, Inputs};
use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_v3::tag_catalog;
use crate::contract_guid_trace::{self, Strategy};
use crate::mission_index::MissionIndex;
use crate::mission_index::demand::DependencyKey;
use crate::mission_places::Where;

#[test]
fn guid_lookup_keeps_the_first_broken_candidate_before_a_valid_alias() -> TestResult {
    let place = |id, name: &str| {
        TestRecord::new(
            id,
            "StarMapObject",
            format!("StarMapObject.{name}"),
            format!("libs/foundry/records/starmap/pu/{name}.xml"),
        )
        .value("name", TestValue::text("@fixture"))
    };
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("StarMapObject").field("name", TestType::Locale))
        .record(place(1, "Broken").with_instance_index(u16::MAX))
        .record(place(2, "Unrelated"))
        .record(place(1, "Valid"))
        .build();
    for strategy in [Strategy::Map, Strategy::Direct] {
        let (result, counts) = contract_guid_trace::capture(strategy, || check(&bytes));
        result?;
        assert_eq!(counts.candidate_counts, 1);
        assert_eq!(counts.positions, 2);
        assert_eq!(counts.publications, 2);
        assert_eq!(counts.places, 1);
        assert_eq!(counts.misses, 1);
    }
    Ok(())
}

fn check(bytes: &[u8]) -> TestResult {
    test_support::with_projection(bytes, |forge, projection| {
        let first = forge.record(0).ok_or("broken place")?;
        let error = first.tree().expect_err("missing instance");
        let guid = first.guid();
        let key = DependencyKey::Place(guid);
        let mut dependencies = Dependencies::new(forge, None)?;
        let mut index = MissionIndex::default();
        let mut coverage = ContractQueryCoverage::default();
        let (tags, _) = tag_catalog::read_contract_context(forge, projection.original(), None)?;
        let inputs = Inputs {
            original: projection.original(),
            tags: &tags,
            places: projection,
            cancel: None,
        };
        dependencies.prepare(key, &inputs, &mut index, &mut coverage)?;
        assert_eq!(coverage.dependencies.forward_records, [0, 2]);
        let [failure] = coverage.dependencies.forward_failures.as_slice() else {
            return Err("only the first place fails".into());
        };
        assert_eq!(failure.record().index(), 0);
        assert_eq!(failure.canonical_error(), Some(&error));
        let mut level = Where::default();
        level.locations.push(guid);
        let found = dependencies
            .places()
            .pickup(&index, &[&level])
            .map_err(|_| "prepared place")?;
        assert_eq!(
            found.len(),
            1,
            "the later valid physical place is available"
        );
        let consulted = BTreeSet::from([key, DependencyKey::Place(Guid::default())]);
        dependencies.publish_place_names(&consulted, projection, None)?;
        Ok(())
    })
}
