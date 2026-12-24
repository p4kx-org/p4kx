// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ptr;

use p4kx_export::catalog_queries::{
    CatalogGuid, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractKey, ReputationMatch, ReputationRankIndex, ReputationSelection, StandingDefinition,
    StandingLevel, StandingRequirement,
};
use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestValue};

use super::{CONTRACT_A, RANK_FIFTY, RANK_TWO_HUNDRED, SUB_ONE, consumer_rank_markers, english};
use crate::commodity_v3_fixture::{self, DcbOrigin, TestResult};
use crate::reputation_fixture;

#[test]
fn rank_index_keeps_contract_layers_aliases_and_selection_gaps() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let database = aliased_standings();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", database.build()))
        .entry(english())
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let key = ContractKey::new(
        commodity_v3_fixture::guid(CONTRACT_A).parse()?,
        Some(commodity_v3_fixture::guid(SUB_ONE).parse()?),
    );
    let (requirements, parent_min) =
        parsed.with_contract_summary(key, None, |summary| -> TestResult<_> {
            let [row]: [_; 1] = summary
                .rows
                .try_into()
                .map_err(|_| "one sub-contract summary")?;
            Ok((row.standing_requirements, row.min_standing_guid))
        })??;
    let [handler, contract, child] = requirements.as_slice() else {
        return Err("three ordered prerequisite layers".into());
    };
    parsed.with_reputation(
        ReputationSelection::contract_requirements(),
        None,
        |snapshot| {
            assert!(
                snapshot.contexts.is_none()
                    && snapshot.perks.is_none()
                    && snapshot.trigger_records.is_none(),
                "the contract selection omits unrelated families"
            );
            let index = snapshot.rank_index();
            assert!(
                matches!(
                    index.standing(parent_min),
                    ReputationMatch::Multiple([_, _])
                ),
                "parent bounds keep both physical aliases"
            );
            check_requirements(&index, handler, contract, child)
        },
    )??;
    let mut selection = ReputationSelection::ranks();
    selection.standings = Some(CatalogRecordSelection::Guid(
        commodity_v3_fixture::guid(RANK_FIFTY).parse()?,
    ));
    parsed.with_reputation(selection, None, |snapshot| {
        check_selection(&snapshot.rank_index(), contract);
    })?;
    parsed
        .values_only()
        .with_reputation(selection, None, |values| {
            check_selection(&values.rank_index(), contract);
        })?;
    Ok(())
}

fn aliased_standings() -> DataForgeBuilder {
    let mut database = consumer_rank_markers::database();
    // The bound GUIDs also name reward amounts. Only physical standings can match.
    for (id, name, threshold) in [
        (RANK_FIFTY, "First", 50),
        (RANK_TWO_HUNDRED, "Upper", 200),
        (RANK_FIFTY, "Second", 75),
    ] {
        database = database.record(reputation_fixture::standing(
            id,
            name,
            threshold,
            false,
            0.0,
            "@faction_acme",
        ));
    }
    database
}

fn check_selection(index: &ReputationRankIndex<'_, '_>, contract: &StandingRequirement) {
    let matched = index.requirement(contract);
    assert!(
        matches!(matched.faction, ReputationMatch::NotRequested),
        "ranks alone omit the faction family"
    );
    assert!(
        matches!(matched.maximum, ReputationMatch::NoMatch),
        "the selected standings exclude the upper bound"
    );
    assert!(
        matches!(matched.minimum, ReputationMatch::Multiple([_, _])),
        "GUID selection retains all physical standing aliases"
    );
}

fn check_requirements(
    index: &ReputationRankIndex<'_, '_>,
    handler: &StandingRequirement,
    contract: &StandingRequirement,
    child: &StandingRequirement,
) -> TestResult {
    let inherited = index.requirement(handler);
    assert!(
        matches!(inherited.requirement.level, StandingLevel::Handler)
            && matches!(inherited.minimum, ReputationMatch::Unspecified)
            && matches!(inherited.maximum, ReputationMatch::Unspecified),
        "an unbounded handler prerequisite stays unbounded"
    );
    assert!(
        matches!(
            index.faction(contract.faction_reputation_guid),
            ReputationMatch::Single(_)
        ),
        "direct faction lookup identifies the same family"
    );
    assert!(
        matches!(index.scope(contract.scope_guid), ReputationMatch::Single(_)),
        "direct scope lookup identifies the same family"
    );
    let parent = index.requirement(contract);
    assert!(
        matches!(parent.requirement.level, StandingLevel::Contract)
            && parent.requirement.exclude == Some(false)
            && matches!(parent.faction, ReputationMatch::Single(_))
            && matches!(parent.scope, ReputationMatch::Single(_)),
        "the parent binds its own faction and scope"
    );
    let ReputationMatch::Multiple([first, second]) = parent.minimum else {
        return Err("both physical lower bounds".into());
    };
    let position = |row: &StandingDefinition<'_>| row.source().record_index().value().copied();
    assert!(
        matches!((position(first), position(second)), (Some(a), Some(b)) if a < b),
        "the two matching physical Records stay distinct and ordered"
    );
    let ReputationMatch::Single(upper) = parent.maximum else {
        return Err("one upper bound".into());
    };
    let child = index.requirement(child);
    assert!(
        matches!(child.requirement.level, StandingLevel::SubContract)
            && child.requirement.exclude == Some(true)
            && matches!(child.minimum, ReputationMatch::Single(row) if ptr::eq(row, upper))
            && matches!(child.maximum, ReputationMatch::Multiple([_, _])),
        "the child preserves its exclusion and reversed bounds without an eligibility decision"
    );
    Ok(())
}

fn dangling_requirements() -> DataForgeBuilder {
    let bounds = (RANK_FIFTY, RANK_TWO_HUNDRED);
    let requirements = TestValue::Array(vec![
        super::prerequisites::standing_prerequisite(false, true, Some(bounds)),
        super::prerequisites::standing_prerequisite(true, false, None),
    ]);
    let contract = TestInstance::new("CareerContract")
        .value("id", TestValue::Guid(CONTRACT_A))
        .value("minStanding", TestValue::Reference(bounds.0))
        .value("maxStanding", TestValue::Reference(bounds.1))
        .value("additionalPrerequisites", requirements);
    let handler = TestInstance::new("ContractGeneratorHandler_List").value(
        "contracts",
        TestValue::Array(vec![TestValue::Struct(contract)]),
    );
    let generator = super::lookups::plain_record(
        super::GENERATOR,
        "ContractGenerator",
        "contracts/contractgenerator/dangling_ranks",
    )
    .value(
        "generators",
        TestValue::Array(vec![TestValue::Struct(handler)]),
    );
    super::structures::structures(
        DataForgeBuilder::new()
            .version(8)
            .enumeration("ECurrency", ["UEC"]),
    )
    .record(generator)
}

#[test]
fn named_missing_reputation_targets_remain_distinct_from_unset_bounds() -> TestResult {
    let (_folder, archive) =
        commodity_v3_fixture::open(&dangling_requirements(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let key = ContractKey::new(commodity_v3_fixture::guid(CONTRACT_A).parse()?, None);
    let (bounded, unbounded) =
        parsed.with_contract_summary(key, None, |snapshot| -> TestResult<_> {
            let [row]: [_; 1] = snapshot
                .rows
                .try_into()
                .map_err(|_| "one parent contract")?;
            let [bounded, unbounded] = row.standing_requirements.as_slice() else {
                return Err("two requirements".into());
            };
            for (actual, expected) in [
                (row.min_standing_guid, RANK_FIFTY),
                (row.max_standing_guid, RANK_TWO_HUNDRED),
                (bounded.faction_reputation_guid, super::FACTION),
                (bounded.scope_guid, super::FACTION_SCOPE),
                (bounded.min_standing_guid, RANK_FIFTY),
                (bounded.max_standing_guid, RANK_TWO_HUNDRED),
            ] {
                assert_eq!(
                    actual.map(CatalogGuid::get),
                    Some(commodity_v3_fixture::guid(expected).parse()?)
                );
            }
            Ok((*bounded, *unbounded))
        })??;
    parsed.with_reputation(
        ReputationSelection::contract_requirements(),
        None,
        |snapshot| {
            let index = snapshot.rank_index();
            let bounded = index.requirement(&bounded);
            assert!(matches!(bounded.faction, ReputationMatch::NoMatch));
            assert!(matches!(bounded.scope, ReputationMatch::NoMatch));
            assert!(matches!(bounded.minimum, ReputationMatch::NoMatch));
            assert!(matches!(bounded.maximum, ReputationMatch::NoMatch));
            let unbounded = index.requirement(&unbounded);
            assert!(matches!(unbounded.minimum, ReputationMatch::Unspecified));
            assert!(matches!(unbounded.maximum, ReputationMatch::Unspecified));
        },
    )?;
    Ok(())
}
