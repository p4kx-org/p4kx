// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::mining_locations::MineableComposition;
use p4kx_export::{CatalogPublicationMode, build_catalog};
use p4kx_extraction::{Archive, ProvenanceMode, SourceInventory, SourcedValue};
use serde_json::{Value, json};

use crate::catalog_loadouts::catalog_item_alignment;
use crate::commodity_v3_fixture::{self as common, TestResult, guid};
use crate::crafting_detail_fixture::POOL;
use crate::harvest_fixture;
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

use super::{cache::Dashboard, fixture};

pub(super) fn check<T>(cell: &SourcedValue<T>, inventory: &SourceInventory) {
    let origin = cell.origin();
    assert_marker_inventory(inventory);
    assert_eq!(
        origin.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "the public consumer receives the marker profile"
    );
    assert_eq!(
        origin.source_uses_refs(),
        [],
        "the consumer receives no uses"
    );
}

fn check_full(catalog: &Value, cell: &Value) -> TestResult {
    let uses = proof::uses(catalog, cell)?;
    assert_ne!(
        uses,
        [] as [&Value; 0],
        "the Full Catalog datum preserves its actual source uses"
    );
    for used in uses {
        proof::source(catalog, used)?;
    }
    Ok(())
}

pub(super) fn verify_dashboard(archive: &Archive, dashboard: &Dashboard) -> TestResult {
    let catalog = full_catalog(archive)?;
    verify_blueprint(&catalog, dashboard)?;
    let location = row(
        &catalog,
        "/missionLocationTemplates",
        "guid",
        &guid(fixture::LOCATION),
    )?;
    let ports = row(
        &catalog,
        "/configurations/itemPorts/rows",
        "ownerGuid",
        &guid(catalog_item_alignment::OWNER),
    )?;
    let disabled = proof::at(location, "/disabled")?;
    let port_name = proof::at(ports, "/ports/value/0/value/name")?;
    for cell in [disabled, port_name] {
        verify_dashboard_cell(&catalog, cell, dashboard.reward_link_encrypted)?;
    }
    assert_eq!(
        disabled["value"], dashboard.location_disabled,
        "authored location status"
    );
    assert_eq!(
        port_name["value"], dashboard.first_port,
        "authored first port"
    );
    proof::closure(&catalog)
}

fn verify_blueprint(catalog: &Value, dashboard: &Dashboard) -> TestResult {
    let reward = row(
        catalog,
        "/declarations/blueprintRewardSources/rows",
        "guid",
        &guid(fixture::REWARD_OWNER),
    )?;
    let pool = row(
        catalog,
        "/definitions/blueprintPools/rows",
        "guid",
        &guid(POOL),
    )?;
    let blueprint = row(
        catalog,
        "/definitions/blueprints/rows",
        "guid",
        &dashboard.blueprint.to_string(),
    )?;
    let pool_link = proof::at(reward, "/pool")?;
    let blueprint_link = proof::at(pool, "/blueprintRewards/value/0/value/blueprintRecord")?;
    let blueprint_guid = proof::at(blueprint, "/guid")?;
    for cell in [pool_link, blueprint_link, blueprint_guid] {
        verify_dashboard_cell(catalog, cell, dashboard.reward_link_encrypted)?;
    }
    assert_eq!(
        proof::at(pool_link, "/value/targetRecordIndex/value")?,
        proof::at(pool, "/recordIndex/value")?,
        "the reward links to the original physical pool"
    );
    assert_eq!(
        proof::at(blueprint_link, "/value/guid/value")?,
        proof::at(blueprint_guid, "/value")?,
        "the authored pool links to the physical Blueprint selected by the consumer"
    );
    Ok(())
}

fn verify_dashboard_cell(catalog: &Value, cell: &Value, encrypted: bool) -> TestResult {
    check_full(catalog, cell)?;
    assert_eq!(
        cell["containsEncryptedSource"],
        json!(encrypted),
        "consumer marker matches the selected Full Catalog cell"
    );
    Ok(())
}

pub(super) fn verify_mining(archive: &Archive, composition: &MineableComposition) -> TestResult {
    let catalog = full_catalog(archive)?;
    let actual: Value = serde_json::from_slice(&serde_json::to_vec(composition)?)?;
    let index = composition
        .source
        .record_index
        .value()
        .ok_or("physical index")?;
    let expected = proof::rows(&catalog, "/mineableCompositions")?
        .iter()
        .find(|row| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64) == Some(u64::from(*index))
        })
        .ok_or("canonical physical composition")?;
    let share = proof::at(expected, "/parts/value/0/value/minPercentage")?;
    assert_eq!(
        share.get("sourceSetComplete"),
        Some(&Value::Bool(true)),
        "known input identity stays complete even when its encryption is unknown"
    );
    let provider = row(
        &catalog,
        "/harvestableProviderPresets",
        "guid",
        &guid(harvest_fixture::PRESET_PLACED),
    )?;
    let resource = row(
        &catalog,
        "/definitions/resourceTypes/rows",
        "guid",
        &guid(harvest_fixture::RESOURCE),
    )?;
    for cell in [
        share,
        proof::at(provider, "/groups")?,
        proof::at(resource, "/guid")?,
    ] {
        check_full(&catalog, cell)?;
    }
    proof::with_origins(expected.clone(), &catalog)?;
    let mut expected = expected.clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        actual, expected,
        "the selected composition retains the producer's ordered values and markers"
    );
    proof::closure(&catalog)
}

fn full_catalog(archive: &Archive) -> TestResult<Value> {
    let mut options = common::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    Ok(serde_json::from_slice(
        build_catalog(archive, options.with_full_provenance())?.json(),
    )?)
}

fn row<'catalog>(
    catalog: &'catalog Value,
    table: &str,
    field: &str,
    guid: &str,
) -> TestResult<&'catalog Value> {
    proof::rows(catalog, table)?
        .iter()
        .find(|row| {
            row.get(field)
                .and_then(|cell| cell.get("value"))
                .and_then(Value::as_str)
                == Some(guid)
        })
        .ok_or_else(|| format!("original {field} {guid} missing in {table}").into())
}
