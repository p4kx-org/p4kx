// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractKey,
    GameTextRef, ParsedCatalogQueries, ReputationSelection, ReputationSnapshot, ResourceNumber,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, DataForgeEntry, Guid, Language, SourcedValue};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, test_key};
use serde::Serialize;
use serde_json::Value;

use super::{
    CONTRACT_A, FACTION, FACTION_SCOPE, database_with_scope, english_entry, english_strings,
};
use crate::commodity_v3_fixture::{TestResult, guid};
use crate::reputation_fixture::{self, STANDING_HIGH, STANDING_LOW};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const LOCALIZED_RANK: &str = "Senior Delivery Specialist";
const RANK_KEY: &str = "fixture_delivery_rank";
const RANK_THRESHOLD: i64 = 4_500;

#[test]
fn default_marker_consumer_resolves_contract_reward_and_localized_rank() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data\\Game2.dcb", database().build()).encrypted())
        .entry(english_entry(
            &english_strings().text(RANK_KEY, LOCALIZED_RANK),
        ))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let input = DataForgeEntry::read(&archive)?;
    let marker = CatalogQuerySession::from_entry(&archive, &input, languages, None)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let catalog = FixtureCatalogs::build(&archive, &input, options)?;
    let expected = ConsumerView {
        faction: guid(FACTION).parse()?,
        scope: guid(FACTION_SCOPE).parse()?,
        reward: 200,
        threshold: RANK_THRESHOLD,
        faction_name: "Acme Emporium".to_owned(),
        rank_name: LOCALIZED_RANK.to_owned(),
    };

    assert_eq!(
        collect(&marker.parsed(None)?, &catalog)?,
        expected,
        "the default profile resolves the original contract and localized reputation values"
    );
    Ok(())
}

pub(super) fn database() -> DataForgeBuilder {
    let builder = reputation_fixture::structures::rank_structs()
        .into_iter()
        .fold(DataForgeBuilder::new(), DataForgeBuilder::structure);
    database_with_scope(builder, reputation_fixture::scope(FACTION_SCOPE))
        .record(reputation_fixture::standing(
            STANDING_LOW,
            "ReputationStanding_Faction_B0_00",
            0,
            false,
            -0.0,
            "@LOC_PLACEHOLDER",
        ))
        .record(reputation_fixture::standing(
            STANDING_HIGH,
            "ReputationStanding_Faction_B0_01",
            RANK_THRESHOLD,
            true,
            24.5,
            "@fixture_delivery_rank",
        ))
}

#[derive(Debug, PartialEq, Eq)]
struct ConsumerView {
    faction: Guid,
    scope: Guid,
    reward: i64,
    threshold: i64,
    faction_name: String,
    rank_name: String,
}

fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    catalog: &FixtureCatalogs,
) -> TestResult<ConsumerView> {
    let key = ContractKey::new(guid(CONTRACT_A).parse()?, None);
    let (faction, scope, reward) =
        parsed.with_contract(key, None, |snapshot| -> TestResult<_> {
            assert_marker_inventory(&snapshot.source_inventory);
            let [contract] = snapshot.rows.as_slice() else {
                return Err("one exact parent contract".into());
            };
            assert_eq!(
                field(&contract.base.guid)?.get(),
                key.contract_guid(),
                "the returned row has the requested contract identity"
            );
            assert!(
                contract.base.sub_contract_guid.value().is_none(),
                "the parent key selects the parent occurrence"
            );
            let wanted_scope = guid(FACTION_SCOPE).parse()?;
            compare_row(catalog, "/projections/contracts/rows", contract)?;
            let gain = field(&contract.base.reputation_gains)?
                .iter()
                .find(|gain| {
                    gain.scope_guid
                        .value()
                        .is_some_and(|guid| guid.get() == wanted_scope)
                })
                .ok_or("the authored faction scope reward")?;
            Ok((
                field(&gain.faction_reputation_guid)?.get(),
                field(&gain.scope_guid)?.get(),
                field(&gain.amount)?.get(),
            ))
        })??;
    let mut selection = ReputationSelection::ranks();
    selection.faction_reputations = Some(CatalogRecordSelection::Guid(faction));
    selection.scopes = Some(CatalogRecordSelection::Guid(scope));
    let (faction_name, rank_name, threshold) =
        parsed.with_reputation(selection, None, |snapshot| reached_rank(&snapshot, catalog))??;
    Ok(ConsumerView {
        faction,
        scope,
        reward,
        threshold,
        faction_name,
        rank_name,
    })
}

fn reached_rank(
    snapshot: &ReputationSnapshot<'_>,
    catalog: &FixtureCatalogs,
) -> TestResult<(String, String, i64)> {
    assert_marker_inventory(&snapshot.source_inventory);
    let factions = &snapshot
        .faction_reputations
        .as_ref()
        .ok_or("faction family")?
        .rows;
    let [faction] = factions.as_slice() else {
        return Err("one reached faction".into());
    };
    let scopes = &snapshot.scopes.as_ref().ok_or("scope family")?.rows;
    let [scope] = scopes.as_slice() else {
        return Err("one reached scope".into());
    };
    compare_row(catalog, "/definitions/factionReputations/rows", faction)?;
    compare_row(catalog, "/definitions/reputationScopes/rows", scope)?;
    let links = field(field(scope.standing_map())?.standings())?;
    let [_, second] = links.as_slice() else {
        return Err("both original rank slots".into());
    };
    let link = field(second)?;
    let standing = snapshot.standing(link).ok_or("the linked rank")?;
    let expected_standing: Guid = guid(STANDING_HIGH).parse()?;
    assert_eq!(
        field(&standing.source().guid())?,
        &expected_standing,
        "the higher standing comes from the Record linked by the original scope"
    );

    compare_row(catalog, "/definitions/reputationStandings/rows", standing)?;
    let ResourceNumber::Int64 { value } = field(standing.progression().min_reputation())? else {
        return Err("the authored Int64 rank threshold".into());
    };
    Ok((
        localized(snapshot, faction.display_name(), catalog)?,
        localized(snapshot, standing.presentation().display_name(), catalog)?,
        value.get(),
    ))
}

fn localized(
    snapshot: &ReputationSnapshot<'_>,
    reference: &SourcedValue<GameTextRef>,
    catalog: &FixtureCatalogs,
) -> TestResult<String> {
    let text = snapshot
        .game_text(field(reference)?)
        .ok_or("reached protected text")?;
    compare_row(catalog, "/texts/gameTexts", text)?;
    let english = field(text.translations())?
        .get("en")
        .ok_or("English translation")?;
    Ok(field(&english.display_text)?.to_string())
}

#[track_caller]
fn field<T>(value: &SourcedValue<T>) -> TestResult<&T> {
    let evidence = value.origin();
    assert_eq!(
        evidence.contains_encrypted_source(),
        Some(true),
        "the field retains its encrypted source marker"
    );
    assert!(
        evidence.source_uses_refs().is_empty(),
        "the SDK field retains no original source-use IDs"
    );
    value
        .value()
        .ok_or_else(|| "the original field value".into())
}

fn compare_row(catalog: &FixtureCatalogs, path: &str, sdk: &impl Serialize) -> TestResult {
    let actual = serde_json::to_value(sdk)?;
    let expected = catalog
        .markers
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or("canonical consumer dataset")?;
    let index = expected
        .iter()
        .position(|row| row == &actual)
        .ok_or_else(|| format!("the SDK value or markers differ from the producer at {path}"))?;
    catalog.assert_row_sources(&format!("{path}/{index}"))
}
