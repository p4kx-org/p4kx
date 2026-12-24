// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};

use super::ReputationSelection;
use crate::catalog_queries::ReputationMatch;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;
use crate::guid_text::CatalogGuid;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn database() -> Vec<u8> {
    const STANDING: &str = "SReputationStandingParams";
    const REWARD: &str = "SReputationRewardAmount";
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(STANDING).field("displayName", TestType::Locale))
        .structure(TestStruct::new(REWARD).field("reputationAmount", TestType::Int64))
        .record(
            TestRecord::new(
                1,
                STANDING,
                "Standing.Rank",
                "libs/foundry/records/reputation/standings/faction/rank.xml",
            )
            .value("displayName", TestValue::text("@rank")),
        )
        .record(
            TestRecord::new(2, REWARD, "Reward.Wide", "fixture/reputation/wide.xml")
                .value("reputationAmount", TestValue::Int64(i64::MAX)),
        )
        .build()
}

fn archive(directory: &std::path::Path) -> Result<Archive, Box<dyn std::error::Error>> {
    let path = directory.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"rank=Synthetic rank\n",
        ))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn rank_index_returns_the_exact_selected_standing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(dir.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    parsed.values_only().with_reputation(
        ReputationSelection::ranks(),
        None,
        |result| -> TestResult {
            let standings = result.standings.as_ref().ok_or("missing standings")?;
            let [row] = standings.rows.as_slice() else {
                return Err("one standing".into());
            };
            let ranks = result.rank_index();
            let key = row.source().guid().value().copied().map(CatalogGuid);
            let ReputationMatch::Single(indexed) = ranks.standing(key) else {
                return Err("one matching standing".into());
            };
            assert!(std::ptr::eq(row, indexed), "same physical standing");
            Ok(())
        },
    )?
}

#[test]
fn reputation_values_skip_observations_and_keep_readable_invalid_fields() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(dir.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let ranks = ReputationSelection::ranks();
    let all = CatalogRecordSelection::All;
    let before = OriginalValueFact::observation_count();
    values.with_reputation(ranks, None, |result| {
        assert_eq!(
            result.available_languages,
            [Language::English],
            "locale read"
        );
        assert_eq!(result.game_texts.len(), 1, "standing label");
    })?;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "no optional standing facts"
    );
    let state = values.with_reputation_reward_amounts(all, None, |result| {
        assert_eq!(result.rows.len(), 1, "physical reward");
        let amount = result.rows[0].reputation_amount();
        assert!(amount.value().is_none(), "wide reward is not narrowed");
        amount.state()
    })?;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "no optional reward facts"
    );
    parsed.with_reputation_reward_amounts(all, None, |checked| {
        assert_eq!(
            checked.coverage.incomplete_fields,
            [1],
            "checked diagnostics remain"
        );
        assert_eq!(
            checked.rows[0].reputation_amount().state(),
            state,
            "retained state"
        );
    })?;
    let reward = OriginalValueFact::observation_count();
    assert!(reward > before, "checked reward observations");
    parsed.with_reputation(ranks, None, |checked| {
        assert_eq!(checked.game_texts.len(), 1, "checked standing label");
    })?;
    assert!(
        OriginalValueFact::observation_count() > reward,
        "checked standing observations"
    );
    Ok(())
}
