// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordSelection, ContractGeneratorFacetSnapshot,
    MissionLocationTemplateSnapshot, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Build, SourcedValue};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{
    self, MissionDisposition, Origins, ScopedTextProof, Table, TestResult,
};
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

const LOCATION: &str = "/missionLocationTemplates";
const FACETS: [&str; 2] = [
    "/configurations/localContractGenerators",
    "/declarations/contractScenarioRequirements",
];
const PRODUCER: &str = "P4KX_MISSION_INPUT_CATALOG_PRODUCER_REVISION";
const LOCATION_CENSUS: &str = "P4KX_MISSION_LOCATION_EXPECTED_CENSUS";
const COLD_SCOPE: &str = "P4KX_MISSION_INPUT_SDK_COLD_SCOPE";

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_mission_inputs_match_one_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    let expected = location_census()?;
    real_archive_catalog_table_parity::with_bound_measurement_from_producer(
        &revision,
        |archive, measurement| {
            let mut origins = Origins::default();
            let (locations, facets) = {
                let session = equipment_input::full_source_session(
                    archive,
                    CatalogLanguageSelection::AllAvailable,
                )?;
                let parsed = session.parsed(None)?;
                let locations = with_locations(archive, &parsed, expected, |snapshot| {
                    LocationProof::retain(snapshot, &mut origins)
                })?;
                let facets = with_facets(archive, &parsed, |snapshot| {
                    retain_facets(snapshot, &mut origins)
                })?;
                (locations, facets)
            };
            let counts = measurement.verify_table_scope(
                FACETS,
                &facets,
                &[(LOCATION, &locations.rows)],
                &origins,
                Some(&locations.texts),
            )?;
            print_line(&format!(
                "complete mission input SDK parity: locations={} facets={:?} sourceUses={} physicalSources={}",
                locations.rows.len(),
                counts.rows,
                counts.source_uses,
                counts.physical_sources,
            ));
            Ok(())
        },
    )
}

#[test]
#[ignore = "standalone cold query: configure the installed Build and one mission input scope"]
fn installed_mission_input_cold_query() -> TestResult {
    let scope = env::var(COLD_SCOPE)?;
    equipment_input::with_archive(|archive| match scope.as_str() {
        "locations" => {
            let session = equipment_input::full_source_session(
                archive,
                CatalogLanguageSelection::AllAvailable,
            )?;
            with_locations(archive, &session.parsed(None)?, location_census()?, |_| {
                Ok(())
            })
        }
        "generator-facets" => {
            let session = equipment_input::full_source_session(
                archive,
                CatalogLanguageSelection::Selected(&[]),
            )?;
            with_facets(archive, &session.parsed(None)?, |_| Ok(()))
        }
        _ => Err("configure locations or generator-facets for the cold witness".into()),
    })
}

fn location_census() -> TestResult<MissionDisposition> {
    let census = env::var(LOCATION_CENSUS)?;
    let (owners, skipped) = census
        .split_once(':')
        .ok_or("expected location rows and skips")?;
    if [owners, skipped]
        .iter()
        .any(|count| count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err("invalid mission location census".into());
    }
    Ok(MissionDisposition {
        owners: owners.parse()?,
        skipped: skipped.parse()?,
    })
}

fn with_locations<T>(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    expected: MissionDisposition,
    inspect: impl FnOnce(&MissionLocationTemplateSnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    parsed.with_mission_location_templates(CatalogRecordSelection::All, None, |snapshot| {
        require_build(archive, snapshot.build.as_ref())?;
        component_family_parity::require_complete(
            LOCATION,
            snapshot.availability,
            snapshot.rows.len(),
            &snapshot.coverage,
        )?;
        let observed = MissionDisposition {
            owners: snapshot.rows.len(),
            skipped: snapshot.coverage.skipped_leftovers,
        };
        if observed != expected || observed.owners == 0 || snapshot.tag_issues.is_none() {
            return Err(format!("expected location census {expected:?}, observed {observed:?}").into());
        }
        print_line(&format!(
            "Mission input SDK: dataset={LOCATION} rows={} skipped={} inventoryUses={} physicalSources={}",
            observed.owners, observed.skipped, snapshot.source_inventory.use_count(),
            snapshot.source_inventory.source_count(),
        ));
        inspect(&snapshot)
    })?
}

fn with_facets<T>(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    inspect: impl FnOnce(&ContractGeneratorFacetSnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    parsed.with_contract_generator_facets(CatalogRecordSelection::All, None, |snapshot| {
        require_build(archive, snapshot.build.as_ref())?;
        if snapshot.coverage.skipped_leftovers != 0 {
            return Err("the original Generator scope excluded records".into());
        }
        let tables = [
            (
                snapshot.local_generator_availability,
                snapshot.local_generators.len(),
            ),
            (
                snapshot.scenario_requirement_availability,
                snapshot.scenario_requirements.len(),
            ),
        ];
        for (path, (availability, rows)) in FACETS.into_iter().zip(tables) {
            component_family_parity::require_complete(
                path,
                availability,
                rows,
                &snapshot.coverage,
            )?;
            print_line(&format!(
                "Mission input SDK: dataset={path} availability={availability:?} rows={rows}",
            ));
        }
        print_line(&format!(
            "Mission Generator facet inventory: sourceUses={} physicalSources={}",
            snapshot.source_inventory.use_count(),
            snapshot.source_inventory.source_count(),
        ));
        inspect(&snapshot)
    })?
}

fn require_build(archive: &Archive, build: Option<&Build>) -> TestResult {
    if build.is_none() || build != archive.build() {
        return Err("the SDK snapshot differs from the original Archive Build".into());
    }
    Ok(())
}

struct LocationProof {
    rows: Vec<Value>,
    texts: ScopedTextProof,
}

impl LocationProof {
    fn retain(
        snapshot: &MissionLocationTemplateSnapshot<'_>,
        origins: &mut Origins,
    ) -> TestResult<Self> {
        let mut rows = Vec::with_capacity(snapshot.rows.len());
        let mut identities = HashSet::new();
        for row in &snapshot.rows {
            if row.source().record_index().value() != Some(&row.record_index())
                || !identities.insert(row.record_index())
            {
                return Err(
                    "the mission location rows lack distinct original Record indices".into(),
                );
            }
            rows.push(real_archive_catalog_table_parity::wire_row(row)?);
        }
        let inventory = &snapshot.source_inventory;
        origins.extend(inventory, &rows)?;
        check_location_text_scope(snapshot)?;
        let mut texts = ScopedTextProof::default();
        let no_public_texts: &[Value] = &[];
        texts.retain(no_public_texts, &snapshot.game_texts, inventory, origins)?;
        Ok(Self { rows, texts })
    }
}

fn check_location_text_scope(snapshot: &MissionLocationTemplateSnapshot<'_>) -> TestResult {
    if snapshot.requested_languages.is_empty()
        || snapshot.available_languages.is_empty()
        || snapshot
            .available_languages
            .iter()
            .any(|locale| !snapshot.requested_languages.contains(locale))
    {
        return Err("mission locations were not read with the complete locale policy".into());
    }
    let mut referenced = HashSet::new();
    for row in &snapshot.rows {
        let names = row.names().value().into_iter().flatten();
        for name in names.filter_map(SourcedValue::value) {
            if let Some(text) = name.display_name.value() {
                referenced.insert(text.as_str());
            }
        }
    }
    let mut returned = HashSet::new();
    for text in &snapshot.game_texts {
        let id = text
            .id()
            .value()
            .ok_or("missing protected mission location text identity")?;
        if !returned.insert(id.as_str()) {
            return Err("the SDK repeated a protected mission location text identity".into());
        }
    }
    if referenced != returned {
        return Err("the SDK text inventory differs from the exact selected location names".into());
    }
    Ok(())
}

fn retain_facets(
    snapshot: &ContractGeneratorFacetSnapshot<'_>,
    origins: &mut Origins,
) -> TestResult<[Table; 2]> {
    let inventory = &snapshot.source_inventory;
    Ok([
        real_archive_catalog_table_parity::capture_rows(
            snapshot.local_generator_availability,
            &snapshot.local_generators,
            inventory,
            origins,
            |row| facet_identity(row, "/source/handler/valueIndex"),
        )?,
        real_archive_catalog_table_parity::capture_rows(
            snapshot.scenario_requirement_availability,
            &snapshot.scenario_requirements,
            inventory,
            origins,
            |row| facet_identity(row, "/source/scenariosValue/valueIndex"),
        )?,
    ])
}

fn facet_identity(row: &Value, occurrence: &str) -> TestResult<(u32, u64)> {
    let record_index = row
        .pointer("/source/recordIndex")
        .and_then(Value::as_u64)
        .and_then(|index| u32::try_from(index).ok())
        .ok_or("missing original Generator Record index")?;
    let value_index = row
        .pointer(occurrence)
        .and_then(Value::as_str)
        .ok_or("missing original Generator arena slot")?
        .parse()?;
    Ok((record_index, value_index))
}
