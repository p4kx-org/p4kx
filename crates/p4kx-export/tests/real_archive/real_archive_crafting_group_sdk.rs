// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::path::PathBuf;

use p4kx_export::catalog_queries::crafting::BlueprintRewardSelection;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::DataForgeEntry;
use serde_json::{Value, json};

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, with_bound_measurement_from_producer,
};
use crate::real_archive_marker_sdk_ab::ProbeMode;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_crafting_group_evidence.rs"]
mod evidence;
use evidence::{Observation, build_identity, crafter_policy_exclusions};

const PRODUCER: &str = "P4KX_CRAFTING_GROUP_CATALOG_PRODUCER_REVISION";
const SCRATCH: &str = "P4KX_CRAFTING_GROUP_SCRATCH";
const COLD_FAMILY: &str = "P4KX_CRAFTING_GROUP_SDK_COLD_FAMILY";
const COLD_EXPECTED: &str = "P4KX_CRAFTING_GROUP_SDK_COLD_EXPECTED";

#[derive(Clone, Copy)]
enum Table {
    Blueprints,
    Tiers,
    Presentation,
    Pools,
    Weights,
    Rewards,
    Crafters,
    Dismantle,
}

const TABLES: [Table; 8] = [
    Table::Blueprints,
    Table::Tiers,
    Table::Presentation,
    Table::Pools,
    Table::Weights,
    Table::Rewards,
    Table::Crafters,
    Table::Dismantle,
];

impl Table {
    const fn path(self) -> &'static str {
        match self {
            Self::Blueprints => "/definitions/blueprints",
            Self::Tiers => "/configurations/blueprintTiers",
            Self::Presentation => "/projections/blueprintPresentation",
            Self::Pools => "/definitions/blueprintPools",
            Self::Weights => "/projections/blueprintPoolWeights",
            Self::Rewards => "/declarations/blueprintRewardSources",
            Self::Crafters => "/definitions/crafters",
            Self::Dismantle => "/definitions/dismantleProcesses",
        }
    }

    const fn owner(self) -> DefinitionOwner {
        match self {
            Self::Tiers => DefinitionOwner::BlueprintTier,
            Self::Presentation => DefinitionOwner::BlueprintPresentation,
            Self::Weights => DefinitionOwner::BlueprintPoolWeights,
            Self::Rewards => DefinitionOwner::BlueprintReward,
            _ => DefinitionOwner::Record,
        }
    }
}

#[derive(Clone, Copy)]
enum Family {
    Blueprints,
    Pools,
    Rewards,
    Crafters,
    Dismantle,
}

const FAMILIES: [Family; 5] = [
    Family::Blueprints,
    Family::Pools,
    Family::Rewards,
    Family::Crafters,
    Family::Dismantle,
];

impl Family {
    const fn name(self) -> &'static str {
        match self {
            Self::Blueprints => "blueprints",
            Self::Pools => "pools",
            Self::Rewards => "reward-sources",
            Self::Crafters => "crafters",
            Self::Dismantle => "dismantle",
        }
    }

    const fn proved_policy_exclusions(self, crafter_exclusions: usize) -> usize {
        if matches!(self, Self::Crafters) {
            crafter_exclusions
        } else {
            0
        }
    }

    fn read(
        self,
        parsed: &ParsedCatalogQueries<'_>,
        observation: Observation<'_, '_>,
    ) -> TestResult<Value> {
        let all = CatalogRecordSelection::All;
        match self {
            Self::Blueprints => read_blueprints(parsed, observation),
            Self::Pools => parsed.with_blueprint_pools(all, None, |data| {
                let mut proof = observation.start(
                    data.build(),
                    data.availability(),
                    data.source_inventory(),
                )?;
                proof.table(Table::Pools, data.rows())?;
                proof.table(Table::Weights, data.weights())?;
                proof.finish(&[("pools", data.coverage())], &Value::Null)
            })?,
            Self::Rewards => parsed.with_blueprint_reward_sources(
                BlueprintRewardSelection::SourceOwners(all),
                None,
                |data| {
                    let mut proof = observation.start(
                        data.build(),
                        data.availability(),
                        data.source_inventory(),
                    )?;
                    proof.table(Table::Rewards, data.rows())?;
                    proof.finish(
                        &[
                            ("owners", data.source_coverage()),
                            ("pools", data.pool_coverage()),
                        ],
                        &json!({
                            "sourceRecordsRead": data.source_records_read(),
                            "poolRecordsRead": data.pool_records_read(),
                        }),
                    )
                },
            )?,
            Self::Crafters => parsed.with_crafters(all, None, |data| {
                let mut proof = observation.start(
                    data.build.as_ref(),
                    data.availability,
                    &data.source_inventory,
                )?;
                proof.table(Table::Crafters, &data.rows)?;
                proof.finish(&[("crafters", &data.coverage)], &Value::Null)
            })?,
            Self::Dismantle => parsed.with_dismantle_processes(all, None, |data| {
                let mut proof = observation.start(
                    data.build.as_ref(),
                    data.availability,
                    &data.source_inventory,
                )?;
                proof.table(Table::Dismantle, &data.rows)?;
                proof.finish(&[("dismantle", &data.coverage)], &Value::Null)
            })?,
        }
    }
}

fn read_blueprints(
    parsed: &ParsedCatalogQueries<'_>,
    observation: Observation<'_, '_>,
) -> TestResult<Value> {
    parsed.with_blueprints(CatalogRecordSelection::All, None, |data| {
        let mut proof =
            observation.start(data.build(), data.availability(), data.source_inventory())?;
        let ranges = data.unsupported_ranges();
        if !ranges.is_empty() {
            return Err(format!(
                "blueprints: unsupported ranges on {} physical Records",
                ranges.len()
            )
            .into());
        }
        proof.table(Table::Blueprints, data.definitions())?;
        proof.table(Table::Tiers, data.tiers())?;
        proof.table(Table::Presentation, data.presentations())?;
        let dependencies = data.dependency_coverage();
        proof.finish(
            &[
                ("blueprints", data.coverage()),
                ("globals", dependencies.globals()),
                ("dismantle", dependencies.dismantle()),
                ("categories", dependencies.categories()),
            ],
            &json!({"unsupportedRangeOwners": ranges.len()}),
        )
    })?
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal Full producer"]
fn installed_crafting_group_matches_one_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    let scratch_root =
        env::var_os(SCRATCH).ok_or("configure the private crafting digest directory")?;
    let scratch = tempfile::tempdir_in(PathBuf::from(scratch_root))?;
    let (counts, expected) =
        with_bound_measurement_from_producer(&producer, |archive, measurement| {
            let mut retained =
                StreamedDefinitionDigests::new(scratch.path(), TABLES.map(Table::owner));
            let expected = {
                let entry = DataForgeEntry::read(archive)?;
                let crafter_exclusions = crafter_policy_exclusions(&entry)?;
                let session = equipment_input::full_source_session_from(
                    archive,
                    &entry,
                    CatalogLanguageSelection::Selected(&[]),
                )?;
                let parsed = session.parsed(None)?;
                let mut expected = Vec::with_capacity(FAMILIES.len());
                for family in FAMILIES {
                    expected.push(family.read(
                        &parsed,
                        Observation::new(
                            family.name(),
                            archive,
                            ProbeMode::Full,
                            Some(&mut retained),
                            family.proved_policy_exclusions(crafter_exclusions),
                        ),
                    )?);
                }
                expected
            };
            let counts = retained.compare(measurement, TABLES.map(Table::path))?;
            Ok((counts, expected))
        })?;
    print_line(&format!(
        "complete crafting group SDK parity: rows={:?} sourceUses={} physicalSources={}",
        counts.rows, counts.source_uses, counts.physical_sources,
    ));
    for claim in expected {
        print_line(&format!("craftingGroupMarkerExpected={claim}"));
    }
    Ok(())
}

#[test]
#[ignore = "standalone cold query: configure one exact family and its verified same-Build census"]
fn installed_crafting_group_marker_cold_query() -> TestResult {
    let family = env::var(COLD_FAMILY)?;
    let family = FAMILIES
        .into_iter()
        .find(|candidate| candidate.name() == family)
        .ok_or("configure exactly one crafting SDK family")?;
    let expected: Value = serde_json::from_str(&env::var(COLD_EXPECTED)?)?;
    equipment_input::with_archive(|archive| {
        let build = archive.build().ok_or("the original Archive has no Build")?;
        if expected["build"] != json!(build_identity(build)) || expected["family"] != family.name()
        {
            return Err("the expected crafting evidence has a different Build or family".into());
        }
        let exclusions = expected
            .get("provedPolicyExclusions")
            .and_then(Value::as_u64)
            .and_then(|count| usize::try_from(count).ok())
            .filter(|count| *count == family.proved_policy_exclusions(*count))
            .ok_or("the expected crafting evidence lacks the proved exclusion count")?;
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let actual = family.read(
            &session.parsed(None)?,
            Observation::new(
                family.name(),
                archive,
                ProbeMode::MarkersOnly,
                None,
                exclusions,
            ),
        )?;
        if actual != expected {
            return Err(format!(
                "{} value, marker or coverage evidence differs",
                family.name()
            )
            .into());
        }
        Ok(())
    })?;
    print_line(&format!("craftingGroupMarkerVerified={expected}"));
    Ok(())
}
