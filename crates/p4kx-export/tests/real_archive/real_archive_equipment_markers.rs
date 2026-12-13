// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::env;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::Archive;
use serde_json::{Value, json};

use super::{RetainedMarkerEvidence, RowDigest, StreamedRowPaths};
use crate::real_archive_catalog_table_parity::{self as parity, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

#[path = "real_archive_equipment_marker_queries.rs"]
mod queries;
#[path = "real_archive_equipment_marker_rows.rs"]
mod rows;
#[path = "real_archive_equipment_marker_tests.rs"]
mod tests;

const EMITTERS: &str = "/configurations/countermeasureEmitters";
const DEFINITIONS: &str = "/definitions/ammoDefinitions";
const RECOIL: &str = "/definitions/weaponActionRecoilDefinitions";
const COMBAT: &str = "/projections/weaponCombatBases";
const MAGAZINES: &str = "/projections/weaponMagazineResolutions";
const ANIMATIONS: &str = "/projections/weaponPlayerAnimationCandidates";
const SELECTIONS: &str = "/projections/weaponProjectileAmmoSelections";
const PATHS: [&str; 7] = [
    EMITTERS,
    DEFINITIONS,
    RECOIL,
    COMBAT,
    MAGAZINES,
    ANIMATIONS,
    SELECTIONS,
];
const QUERIES: [&str; 5] = [SELECTIONS, RECOIL, COMBAT, MAGAZINES, ANIMATIONS];

type Tables = BTreeMap<&'static str, RowDigest>;

fn with_queries<T>(
    archive: &Archive,
    inspect: impl FnOnce(&ParsedCatalogQueries<'_>) -> TestResult<T>,
) -> TestResult<T> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    inspect(&parsed)
}

fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    path: &str,
    tables: &mut Tables,
) -> TestResult<Value> {
    let mut output = rows::Output::default();
    match path {
        SELECTIONS => queries::projectiles(parsed, &mut output)?,
        RECOIL => queries::recoil(parsed, &mut output)?,
        COMBAT => queries::combat(parsed, &mut output)?,
        MAGAZINES => queries::magazines(parsed, &mut output)?,
        ANIMATIONS => queries::animations(parsed, &mut output)?,
        _ => return Err("unknown equipment marker query".into()),
    }
    output.finish(tables)
}

fn ordered(mut tables: Tables) -> TestResult<[RowDigest; PATHS.len()]> {
    let mut result = Vec::new();
    for path in PATHS {
        result.push(
            tables
                .remove(path)
                .ok_or_else(|| format!("missing SDK table {path}"))?,
        );
    }
    if !tables.is_empty() {
        return Err("extra SDK table".into());
    }
    result
        .try_into()
        .map_err(|_| "wrong SDK table count".into())
}

#[test]
#[ignore = "installed Archive and retained Normal Full from the same Build"]
fn installed_equipment_markers_match_retained_catalog() -> TestResult {
    let producer = env::var("P4KX_EQUIPMENT_MARKER_PRODUCER_REVISION")?;
    let proof = parity::with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let (tables, claims) = with_queries(archive, |parsed| {
            let mut tables = Tables::new();
            let mut claims = BTreeMap::new();
            for path in QUERIES {
                claims.insert(path, collect(parsed, path, &mut tables)?);
            }
            Ok((tables, claims))
        })?;
        let counts = measurement.verify_retained_marker_scope(
            StreamedRowPaths::Tables(PATHS),
            [DatasetAvailability::Available; PATHS.len()],
            RetainedMarkerEvidence {
                rows: ordered(tables)?,
                members: &[],
                texts: None,
            },
            |_| {},
            |_| Ok(()),
        )?;
        if counts.rows.contains(&0) || counts.source_uses == 0 || counts.physical_sources == 0 {
            return Err(
                "retained equipment proof lacks positive rows or contributing sources".into(),
            );
        }
        Ok(
            json!({"queries":claims,"sourceUses":counts.source_uses,"physicalSources":counts.physical_sources}),
        )
    })?;
    real_archive_verification::print_line(&format!("equipmentMarkerExpected={proof}"));
    Ok(())
}

#[test]
#[ignore = "one installed SDK query per fresh measured process"]
fn installed_equipment_marker_cold_query() -> TestResult {
    let path = env::var("P4KX_EQUIPMENT_MARKER_QUERY")?;
    let expected: Value = serde_json::from_str(&env::var("P4KX_EQUIPMENT_MARKER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| {
        let observed = with_queries(archive, |parsed| collect(parsed, &path, &mut Tables::new()))?;
        if observed != expected {
            return Err("cold equipment scope or marker sequence differs".into());
        }
        real_archive_verification::print_line(&format!("equipmentMarkerVerified={observed}"));
        Ok(())
    })
}
