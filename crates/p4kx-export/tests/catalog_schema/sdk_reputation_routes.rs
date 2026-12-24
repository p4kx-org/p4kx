// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, FactionReputationDefinition, ReputationRows,
    ReputationSelection, ScopeDefinition, StandingDefinition,
};
use p4kx_extraction::{Archive, DataForgeEntry, FieldOrigin};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::super::{FACTION_REPUTATIONS, REPUTATION_SCOPES, REPUTATION_STANDINGS};
use super::{
    Route, TestResult,
    fixture_catalogs::{FixtureCatalogs, assert_marker_inventory},
    reputation_fixture,
};

pub(super) fn read() -> TestResult<[Route; 3]> {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        reputation_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalogs = FixtureCatalogs::build(&archive, &entry, CatalogOptions::new(UNIX_EPOCH))?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    session.with_reputation(ReputationSelection::all(), None, |snapshot| {
        super::record_values::reputation(&session, ReputationSelection::all(), &snapshot)?;
        let factions = snapshot
            .faction_reputations
            .ok_or("faction reputation result")?;
        let scopes = snapshot.scopes.ok_or("scope result")?;
        let standings = snapshot.standings.ok_or("standing result")?;
        let [faction, ..] = factions.rows.as_slice() else {
            return Err("the selected faction reputation fixture".into());
        };
        let [scope] = scopes.rows.as_slice() else {
            return Err("the selected scope fixture".into());
        };
        let [standing, ..] = standings.rows.as_slice() else {
            return Err("the selected standing fixture".into());
        };
        assert_marker_inventory(&snapshot.source_inventory);
        check_fields(&catalogs, faction, scope, standing)?;
        Ok([
            witness(FACTION_REPUTATIONS, &factions, &catalogs.markers)?,
            witness(REPUTATION_SCOPES, &scopes, &catalogs.markers)?,
            witness(REPUTATION_STANDINGS, &standings, &catalogs.markers)?,
        ])
    })?
}

fn check_fields(
    catalogs: &FixtureCatalogs,
    faction: &FactionReputationDefinition<'_>,
    scope: &ScopeDefinition<'_>,
    standing: &StandingDefinition<'_>,
) -> TestResult {
    let slots = scope.standings().ok_or("ordered original standing slots")?;
    let relations = faction.relations();
    let hostile = relations
        .hostility_params()
        .value()
        .ok_or("original hostile standing rule")?;
    for (dataset, path, origin) in [
        (
            FACTION_REPUTATIONS,
            "displayName",
            faction.display_name().origin(),
        ),
        (FACTION_REPUTATIONS, "allies", relations.allies().origin()),
        (
            FACTION_REPUTATIONS,
            "hostilityParams/value/scope",
            hostile.scope().origin(),
        ),
        (
            FACTION_REPUTATIONS,
            "hostilityParams/value/standing",
            hostile.standing().origin(),
        ),
        (
            REPUTATION_SCOPES,
            "standingMap/value/standings",
            slots.origin(),
        ),
        (
            REPUTATION_STANDINGS,
            "minReputation",
            standing.min_reputation().origin(),
        ),
    ] {
        check_original_origin(origin, catalogs, &format!("{dataset}/rows/0/{path}"))?;
    }
    Ok(())
}

fn check_original_origin(
    origin: &FieldOrigin,
    catalogs: &FixtureCatalogs,
    path: &str,
) -> TestResult {
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "original encrypted field at {path}"
    );
    assert!(
        origin.source_set_complete() && origin.source_uses_refs().is_empty(),
        "the public original marker is complete at {path}"
    );
    catalogs.assert_payload(path)
}

fn witness<Row: JsonSchema + Serialize>(
    dataset: &'static str,
    result: &ReputationRows<Row>,
    catalog: &Value,
) -> TestResult<Route> {
    let expected = catalog
        .pointer(dataset)
        .ok_or("canonical reputation table")?;
    let table = json!({"availability": result.availability, "rows": &result.rows});
    assert_eq!(
        &table, expected,
        "canonical rows and encryption markers for {dataset}"
    );
    Route::queried_rows(dataset, &result.rows, None)
}
