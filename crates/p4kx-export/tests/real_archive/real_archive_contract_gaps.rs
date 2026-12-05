// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The places, the giver faction and the blueprint rewards of the contracts in the P4KX
//! catalog of a real Archive; runs with `--ignored` when `P4KX_DATA_P4K` names one.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::time::SystemTime;

use p4kx_export::{CatalogOptions, build_catalog};
use p4kx_extraction::Archive;
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde_json::Value;

use crate::real_archive_contracts::{
    reputation_gain_amount, reputation_gain_text, reputation_gains,
};
use crate::real_archive_verification::print_line;

type TestResult = Result<(), Box<dyn Error>>;

fn catalog() -> Result<Value, Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let built = build_catalog(
        &archive,
        CatalogOptions::new(SystemTime::now()).with_full_provenance(),
    )?;
    Ok(serde_json::from_slice(built.json())?)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn every_contract_links_its_places_and_reports_pickup_list_lengths() -> TestResult {
    let catalog = catalog()?;
    let localities = crate::real_archive_verification::guids(&catalog, "missionLocalities")?;
    let objects = crate::real_archive_verification::guids(&catalog, "starmapObjects")?;
    let contracts = crate::real_archive_contracts::v3::rows(&catalog)?;
    let (mut with_places, mut max_pickup, mut unlinked) = (0_usize, 0_usize, 0_usize);
    for entry in contracts {
        let offered = &entry["offeredAt"];
        let linked = offered["localityGuids"].as_array().ok_or("localityGuids")?;
        let located = offered["locations"].as_array().ok_or("locations")?;
        for guid in linked {
            if !localities.contains(guid.as_str().unwrap_or_default()) {
                unlinked += 1;
            }
        }
        for place in located {
            let guid = place["starmapObjectGuid"].as_str().unwrap_or_default();
            if !objects.contains(guid) {
                unlinked += 1;
            }
        }
        if !linked.is_empty() || !located.is_empty() {
            with_places += 1;
        }
        let pickup = entry["pickupPlaces"]
            .as_array()
            .ok_or("pickupPlaces")?
            .len();
        if pickup > 0 {
            assert!(
                !linked.is_empty() || !located.is_empty(),
                "a contract with a pickup place states where it is offered"
            );
        }
        max_pickup = max_pickup.max(pickup);
    }
    print_line(&format!(
        "{} entries, {with_places} state a place, largest pickup list {max_pickup}, {unlinked} links without an entry",
        contracts.len()
    ));
    let added: usize = contracts
        .iter()
        .map(|entry| {
            ["offeredAt", "giverFaction", "blueprintRewards"]
                .iter()
                .map(|key| key.len() + entry[*key].to_string().len() + 4)
                .sum::<usize>()
        })
        .sum();
    print_line(&format!(
        "the three new fields add about {added} bytes of JSON"
    ));
    assert!(with_places > 0, "some contract is offered somewhere");
    assert_eq!(unlinked, 0, "every link resolves in this Archive");
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn the_giver_faction_follows_the_handler_then_a_positive_result_then_a_prerequisite() -> TestResult
{
    let catalog = catalog()?;
    let contracts = crate::real_archive_contracts::v3::rows(&catalog)?;
    if contracts.is_empty() {
        return Err("expected contracts for giver verification".into());
    }
    let mut counts = HashMap::new();
    for entry in contracts {
        *counts
            .entry(check_giver(
                entry,
                crate::catalog_v3_consumer::source_value,
            )?)
            .or_insert(0_usize) += 1;
    }
    print_line(&format!(
        "{} entries with giver sources {counts:?}",
        contracts.len()
    ));
    print_line(&result_giver_census(contracts)?);
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn the_blueprint_rewards_of_an_entry_match_the_reward_sources_of_the_pools() -> TestResult {
    let catalog = catalog()?;
    let contracts = crate::real_archive_contracts::v3::rows(&catalog)?;
    let rewards =
        crate::catalog_v3_consumer::table(&catalog, "/declarations/blueprintRewardSources")?;
    let mut sources: HashMap<&str, HashSet<&str>> = HashMap::new();
    for source in rewards {
        if let (Some(contract), Some(pool)) = (
            source.pointer("/contractId/value").and_then(Value::as_str),
            source
                .pointer("/pool/value/guid/value")
                .and_then(Value::as_str),
        ) {
            sources.entry(contract).or_default().insert(pool);
        }
    }
    let mut entries = 0_usize;
    let mut listed: HashMap<&str, HashSet<&str>> = HashMap::new();
    for entry in contracts {
        let (contract, sub) = crate::real_archive_contracts::v3::identity(entry)?;
        let rewards = entry["blueprintRewards"]
            .as_array()
            .ok_or("blueprintRewards")?;
        let found = listed.entry(contract).or_default();
        for reward in rewards {
            let pool = reward["poolGuid"].as_str().unwrap_or_default();
            assert!(
                sources
                    .get(contract)
                    .is_some_and(|pools| pools.contains(pool)),
                "{contract} lists a pool that no reward source states"
            );
            found.insert(pool);
            entries += 1;
        }
        if sub.is_none() {
            continue;
        }
        let own = rewards
            .iter()
            .filter_map(|reward| reward["poolGuid"].as_str())
            .collect::<HashSet<_>>();
        assert_eq!(
            &own, found,
            "a sub contract of {contract} shares the results of its contract"
        );
    }
    let missed: usize = sources
        .iter()
        .filter_map(|(contract, pools)| Some(pools.difference(listed.get(contract)?).count()))
        .sum();
    print_line(&format!(
        "{entries} blueprint rewards on {} contracts; {missed} reward sources are not in an entry",
        listed.values().filter(|found| !found.is_empty()).count()
    ));
    assert_eq!(
        missed, 3,
        "exactly the three results that fire on the second outcome are left out"
    );
    assert!(entries > 0, "some entry hands out a blueprint");
    Ok(())
}

type ReadValue = fn(&Value) -> Result<Option<&Value>, Box<dyn Error>>;

/// Checks the first eligible giver in a contract or board summary.
pub(super) fn check_giver(
    entry: &Value,
    read: ReadValue,
) -> Result<Option<&'static str>, Box<dyn Error>> {
    let faction = entry
        .get("faction")
        .ok_or("missing handler faction field")?;
    let giver = entry.get("giverFaction").ok_or("missing giver field")?;
    let expected = if faction.is_null() {
        expected_fallback(entry, read)?
    } else {
        assert_eq!(
            giver.get("faction"),
            Some(faction),
            "handler faction for {:?}",
            entry.get("guid")
        );
        Some((
            "handler",
            faction
                .get("guid")
                .and_then(Value::as_str)
                .ok_or("handler GUID")?,
        ))
    };
    let Some((source, guid)) = expected else {
        assert!(
            giver.is_null(),
            "unexpected giver for {:?}",
            entry.get("guid")
        );
        return Ok(None);
    };
    assert_eq!(
        giver.get("source").and_then(Value::as_str),
        Some(source),
        "giver source for {:?}",
        entry.get("guid")
    );
    assert_eq!(
        giver.pointer("/faction/guid").and_then(Value::as_str),
        Some(guid),
        "first eligible faction for {:?}",
        entry.get("guid")
    );
    Ok(Some(source))
}

fn expected_fallback<'a>(
    entry: &'a Value,
    read: ReadValue,
) -> Result<Option<(&'static str, &'a str)>, Box<dyn Error>> {
    let payload =
        |row: &'a Value, key: &str| read(row.get(key).ok_or_else(|| format!("missing {key}"))?);
    let gains = payload(entry, "reputationGains")?
        .and_then(Value::as_array)
        .ok_or("missing reputation gains")?;
    for gain in gains {
        let amount = payload(gain, "amount")?
            .map(|value| value.as_str().ok_or("signed amount text"))
            .transpose()?
            .map(str::parse::<i64>)
            .transpose()?;
        if amount.is_some_and(|value| value > 0)
            && let Some(guid) = payload(gain, "factionReputationGuid")?.and_then(Value::as_str)
            && payload(gain, "factionReputationName")?
                .and_then(Value::as_str)
                .is_some()
        {
            return Ok(Some(("reputationResult", guid)));
        }
    }
    let requirements = entry
        .get("standingRequirements")
        .and_then(Value::as_array)
        .ok_or("missing standing requirements")?;
    Ok(requirements
        .iter()
        .filter(|req| req.get("exclude").and_then(Value::as_bool) != Some(true))
        .find_map(|req| req.get("factionReputationGuid")?.as_str())
        .map(|guid| ("reputationPrerequisite", guid)))
}

/// Counts the `reputationResult` entries with more than one distinct positive faction and the
/// scopes of the picked gains.
#[expect(
    clippy::indexing_slicing,
    reason = "indexing a JSON value by key yields null, never a panic"
)]
fn result_giver_census(contracts: &[Value]) -> Result<String, Box<dyn Error>> {
    let mut several = 0_usize;
    let mut scopes: HashMap<String, usize> = HashMap::new();
    for entry in contracts {
        if entry["giverFaction"]["source"] != "reputationResult" {
            continue;
        }
        let giver = entry["giverFaction"]["faction"]["guid"]
            .as_str()
            .ok_or("giver faction GUID")?;
        let mut factions = HashSet::new();
        let mut picked_scope = None;
        for gain in reputation_gains(entry)? {
            if reputation_gain_amount(gain)?.is_some_and(|amount| amount > 0)
                && let Some(faction) = reputation_gain_text(gain, "factionReputationGuid")?
            {
                factions.insert(faction);
                if picked_scope.is_none() && faction == giver {
                    picked_scope = Some(reputation_gain_text(gain, "scopeName")?.unwrap_or("none"));
                }
            }
        }
        several += usize::from(factions.len() > 1);
        *scopes
            .entry(picked_scope.unwrap_or("none").to_owned())
            .or_default() += 1;
    }
    Ok(format!(
        "reputationResult: {several} entries with several positive factions; picked scopes {scopes:?}"
    ))
}
