// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::DataForge;
use p4kx_testkit::{TestStruct, TestType, TestValue};
use serde_json::json;

use crate::health_origin_assertions::{self as origin, declaration_fixture};
use crate::health_origin_fixture::{Fixture, Input, TestResult};

use super::{
    RANK_TWO_HUNDRED, amount_cell, assert_use, at_header, database, incomplete_amount, lookups,
    source,
};

const REWARD_TYPE: &str = "SReputationRewardAmount";
const AMOUNT: i64 = -19;

const PATHS: [&str; 2] = [
    "reputation/rewards/guildreprewardvalues/typed",
    "contracts/contracttemplates/typed",
];

fn typed_candidate(path: &str) -> Vec<u8> {
    source::with_duplicate_reward(database())
        .structure(TestStruct::new(REWARD_TYPE).field("reputationAmount", TestType::Int64))
        .record(
            lookups::plain_record(RANK_TWO_HUNDRED, REWARD_TYPE, path)
                .value("reputationAmount", TestValue::Int64(AMOUNT)),
        )
        .build()
}

#[test]
fn typed_nominal_reward_retains_the_original_path_and_type() -> TestResult {
    for path in PATHS {
        check_readable(path)?;
    }
    Ok(())
}

fn check_readable(path: &str) -> TestResult {
    let bytes = typed_candidate(path);
    let fixture = Fixture::open(&bytes, Input::Plain, Vec::new())?;
    let forge = fixture.entry.open()?;
    let target = forge.records().last().ok_or("typed candidate")?;
    assert_eq!(
        target.type_name()?,
        REWARD_TYPE,
        "the candidate has the canonical type"
    );
    let (_, catalog) = fixture.diagnostic()?;
    let amount = amount_cell(&catalog, &AMOUNT.to_string())?;
    assert_eq!(
        amount.get("sourceSetComplete"),
        Some(&json!(true)),
        "the typed candidate is fully readable"
    );
    let uses = origin::uses(&catalog, amount)?;
    for field in ["guid", "recordIndex", "fileName", "sourceType"] {
        assert_use(
            &uses,
            "dataforgeRecordHeader",
            target.index(),
            field,
            "selector",
        );
    }
    origin::closure(&catalog)
}

#[test]
fn unreadable_type_retains_the_path_and_cannot_certify_a_lower_reward() -> TestResult {
    for path in PATHS {
        check_unreadable(path)?;
    }
    Ok(())
}

fn check_unreadable(path: &str) -> TestResult {
    let mut bytes = typed_candidate(path);
    declaration_fixture::corrupt_definition_name(&mut bytes, REWARD_TYPE)?;
    let forge = DataForge::open(&bytes)?;
    let target = forge.records().last().ok_or("typed candidate")?;
    assert!(
        target.record_path().is_ok(),
        "the candidate path remains readable"
    );
    assert!(
        target.type_name().is_err(),
        "only the candidate type is damaged"
    );
    let fixture = Fixture::open(&bytes, Input::Plain, Vec::new())?;
    let (_, catalog) = fixture.diagnostic()?;
    let amount = incomplete_amount(&catalog)?;
    let uses = origin::uses(&catalog, amount)?;
    assert_use(
        &uses,
        "dataforgeRecordHeader",
        target.index(),
        "fileName",
        "selector",
    );
    assert!(
        uses.iter().all(|used| !at_header(used, target.index())
            || used.pointer("/location/field") != Some(&json!("sourceType"))),
        "an unreadable type cannot contribute a selector value"
    );
    let inventory = origin::rows(&catalog, "/provenance/uses")?;
    let all: Vec<_> = inventory.iter().collect();
    assert_use(
        &all,
        "dataforgeRecordHeader",
        target.index(),
        "sourceType",
        "attempted",
    );
    origin::closure(&catalog)
}
