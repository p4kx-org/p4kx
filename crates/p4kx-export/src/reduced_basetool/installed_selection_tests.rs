// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::io::{self, Write};

use p4kx_extraction::{Archive, ArchiveWatch};
use p4kx_testkit::{real_archive_path, watchdog};
use serde_json::Value;

use super::selected_texts::SelectedTexts;
use super::{
    factions, location_inventories, quantum_drives, reputation_catalog, resource_types,
    shield_generators, starmap_definitions, starmap_objects,
};
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_reduced_locations_reputation_and_components() -> TestResult {
    watchdog::start();
    let path = real_archive_path().map_err(|_| "configured Archive")?;
    let archive = Archive::open(path).map_err(|_| "open installed Archive")?;
    let watch = ArchiveWatch::new(&archive);
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    let mut texts = SelectedTexts::default();
    let types = starmap_definitions::collect_types(&parsed, dir, None, &mut texts)?;
    let amenities = starmap_definitions::collect_amenities(&parsed, dir, None)?;
    let objects = starmap_objects::collect(
        &parsed,
        &starmap_objects::Dependencies {
            types: &types.targets,
            amenities: &amenities.targets,
        },
        dir,
        None,
        &mut texts,
    )?;
    let inventories = location_inventories::collect(&parsed, &objects.targets, dir, None)?;
    check_registration_links(&serde_json::to_value(inventories)?)?;

    let ranks = reputation_catalog::collect(&parsed, dir, None, &mut texts)?;
    let groups = factions::collect(&parsed, &ranks.faction_targets, dir, None, &mut texts)?;
    let reputations = serde_json::to_value(ranks.factions)?;
    let rows = reputations
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("reputation rows")?;
    let lawful = rows
        .iter()
        .filter(|row| row.pointer("/lawful/value").is_some_and(Value::is_boolean))
        .count();
    let resources = resource_types::collect(&parsed, dir, None, &mut texts)?;
    let drives = quantum_drives::collect(&parsed, dir, None)?;
    let shields = shield_generators::collect(&parsed, dir, None)?;
    watch
        .check()
        .map_err(|_| "Archive changed during reduced survey")?;
    writeln!(
        io::stdout().lock(),
        "factions={} reputations={} lawful={lawful} scopes={} standings={} resources={} drives={} shields={}",
        groups.table.len(),
        rows.len(),
        ranks.scopes.len(),
        ranks.standings.len(),
        resources.definitions.len(),
        drives.len(),
        shields.len()
    )?;
    assert!(lawful > 0 && !rows.is_empty());
    assert!(resources.definitions.len() > 0 && drives.len() > 0 && shields.len() > 0);
    Ok(())
}

fn check_registration_links(table: &Value) -> TestResult {
    let owners = table
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("owners")?;
    let mut registrations = 0;
    let mut redirects = 0;
    let mut locations = BTreeSet::new();
    for owner in owners {
        for slot in owner
            .pointer("/locations/value")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let location = slot
                .pointer("/value/location/value/guid/value")
                .and_then(Value::as_str)
                .ok_or("location GUID")?;
            for flag in ["visibleToPlayer", "lawful", "impoundLocation"] {
                assert!(
                    slot.pointer(&format!("/value/{flag}/value"))
                        .is_some_and(Value::is_boolean)
                );
            }
            registrations += 1;
            locations.insert(location);
        }
        for redirect in owner
            .pointer("/locationRedirects/value")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for link in ["location", "inventoryLocation"] {
                assert!(
                    redirect
                        .pointer(&format!("/value/{link}/value/guid/value"))
                        .is_some_and(Value::is_string)
                );
            }
            redirects += 1;
        }
    }
    writeln!(
        io::stdout().lock(),
        "owners={} registrations={registrations} locations={} redirects={redirects}",
        owners.len(),
        locations.len()
    )?;
    assert!(registrations > 0);
    Ok(())
}
