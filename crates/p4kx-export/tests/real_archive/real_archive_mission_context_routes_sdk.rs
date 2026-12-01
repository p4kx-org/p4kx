// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

use p4kx_export::Kind;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_extraction::{DataForgeEntry, SourceInventory};
use serde::Serialize;
use serde_json::Value;

use super::super::{collect_references, wire_row, with_bound_measurement_from_producer};
use super::{
    BoundMeasurement, Counts, OrderedRows, ScopedTextProof, StreamedComponentDigests,
    StreamedRowPaths, TestResult, capture_inventory, fingerprint, spill,
};
use crate::real_archive_marker_sdk_ab::ProbeMode;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_mission_context_route_query.rs"]
mod query;

use query::OwnerScopes;

const PRODUCER: &str = "P4KX_MISSION_CONTEXT_ROUTE_CATALOG_PRODUCER_REVISION";
const SCRATCH: &str = "P4KX_MISSION_CONTEXT_ROUTE_SCRATCH";
const DATASET: &str = "P4KX_MISSION_CONTEXT_ROUTE_COLD_DATASET";
const EXPECTED: &str = "P4KX_MISSION_CONTEXT_ROUTE_MARKER_EXPECTED";

#[derive(Clone, Copy)]
enum Route {
    Generators,
    Scenarios,
    Templates,
    Brokers,
    PropertySets,
}

const ROUTES: [Route; 5] = [
    Route::Generators,
    Route::Scenarios,
    Route::Templates,
    Route::Brokers,
    Route::PropertySets,
];

impl Route {
    const fn dataset(self) -> &'static str {
        match self {
            Self::Generators => "/definitions/contractGenerators",
            Self::Scenarios => "/contractScenarios",
            Self::Templates => "/configurations/contractTemplates",
            Self::Brokers => "/configurations/missionBrokerEntries",
            Self::PropertySets => "/missionPropertySets",
        }
    }

    const fn rows_path(self) -> &'static str {
        match self {
            Self::Generators => "/definitions/contractGenerators/rows",
            Self::Templates => "/configurations/contractTemplates/rows",
            Self::Brokers => "/configurations/missionBrokerEntries/rows",
            _ => self.dataset(),
        }
    }

    const fn availability_path(self) -> Option<&'static str> {
        match self {
            Self::Generators => Some("/definitions/contractGenerators/availability"),
            Self::Templates => Some("/configurations/contractTemplates/availability"),
            Self::Brokers => Some("/configurations/missionBrokerEntries/availability"),
            Self::Scenarios | Self::PropertySets => None,
        }
    }

    const fn owner_kind(self) -> Kind {
        match self {
            Self::Generators | Self::PropertySets => Kind::Contracts,
            Self::Scenarios => Kind::ContractScenarios,
            Self::Templates => Kind::ContractTemplates,
            Self::Brokers => Kind::MissionBrokerEntries,
        }
    }
}

struct RowProof<'scratch> {
    rows: StreamedComponentDigests<'scratch, { ROUTES.len() }>,
    availability: [Option<DatasetAvailability>; ROUTES.len()],
    texts: ScopedTextProof,
}

impl<'scratch> RowProof<'scratch> {
    fn new(directory: &'scratch Path) -> Self {
        let mut rows = StreamedComponentDigests::for_tables(directory);
        rows.rows = std::array::from_fn(|_| OrderedRows::in_wire_order());
        Self {
            rows,
            availability: [None; ROUTES.len()],
            texts: ScopedTextProof::default(),
        }
    }

    fn retain(
        &mut self,
        route: Route,
        availability: DatasetAvailability,
        rows: &[impl Serialize],
        protected: &[impl Serialize],
        inventory: &SourceInventory,
    ) -> TestResult {
        let slot = route as usize;
        let ordered = self
            .rows
            .rows
            .get_mut(slot)
            .ok_or("unknown mission route")?;
        let mut references = HashSet::new();
        for row in rows {
            let wire = wire_row(row)?;
            record_references(&wire, &mut references);
            ordered.append_row(fingerprint(wire)?)?;
        }
        if references.is_empty() {
            return Err(format!(
                "{}: route rows lack contributing source uses",
                route.dataset()
            )
            .into());
        }
        self.texts
            .retain_with(&[] as &[Value], protected, |wires| {
                for wire in wires {
                    record_references(wire, &mut references);
                }
                Ok(())
            })?;
        capture_inventory(
            inventory,
            references,
            |id, wire| spill(&mut self.rows.uses, id, wire),
            |id, wire| spill(&mut self.rows.sources, id, wire),
        )?;
        let state = self
            .availability
            .get_mut(slot)
            .ok_or("unknown mission route")?;
        if state.replace(availability).is_some() {
            return Err("retained mission route was reported twice".into());
        }
        Ok(())
    }

    fn compare(self, measurement: &BoundMeasurement) -> TestResult<Counts<{ ROUTES.len() }>> {
        let Self {
            rows,
            availability,
            texts,
        } = self;
        let [
            Some(generators),
            Some(scenarios),
            Some(templates),
            Some(brokers),
            Some(property_sets),
        ] = availability
        else {
            return Err("the retained proof is missing a mission route".into());
        };
        let states = [generators, scenarios, templates, brokers, property_sets];
        measurement.verify_streamed_scope(
            StreamedRowPaths::Arrays(ROUTES.map(Route::rows_path)),
            states,
            rows,
            Some(&texts),
            |capture| {
                for path in ROUTES.into_iter().filter_map(Route::availability_path) {
                    capture.keep(path);
                }
            },
            |catalog| {
                for (route, state) in ROUTES.into_iter().zip(states) {
                    if let Some(path) = route.availability_path()
                        && catalog.pointer(path) != Some(&serde_json::to_value(state)?)
                    {
                        return Err(format!("{path}: retained mission availability differs").into());
                    }
                }
                Ok(())
            },
        )
    }
}

fn record_references(wire: &Value, references: &mut HashSet<String>) {
    let mut row_refs = HashSet::new();
    collect_references(wire, &mut row_refs);
    for id in row_refs {
        if !references.contains(id) {
            references.insert(id.to_owned());
        }
    }
}

#[test]
#[ignore = "same Build: configure the installed Archive and sealed Normal Full producer"]
fn installed_mission_context_routes_match_one_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    let directory =
        PathBuf::from(env::var_os(SCRATCH).ok_or("configure the mission digest directory")?);
    let scratch = tempfile::tempdir_in(directory)?;
    let (counts, claims) =
        with_bound_measurement_from_producer(&producer, |archive, measurement| {
            let input = DataForgeEntry::read(archive)?;
            let original = OwnerScopes::read(&input)?;
            let mode = ProbeMode::Full;
            let session = CatalogQuerySession::from_entry(
                archive,
                &input,
                CatalogLanguageSelection::AllAvailable,
                None,
            )?
            .with_provenance_mode(mode.sdk());
            let parsed = session.parsed(None)?;
            let mut retained = RowProof::new(scratch.path());
            let mut claims = Vec::new();
            for route in ROUTES {
                let scope = original
                    .get(route.owner_kind())
                    .ok_or("missing original owner scope")?;
                claims.push(query::observe(
                    archive,
                    &parsed,
                    route,
                    mode,
                    Some(scope),
                    Some(&mut retained),
                )?);
            }
            let counts = retained.compare(measurement)?;
            Ok((counts, claims))
        })?;
    print_line(&format!(
        "Mission context routes retained parity: rows={:?} sourceUses={} physicalSources={}",
        counts.rows, counts.source_uses, counts.physical_sources,
    ));
    for claim in claims {
        print_line(&format!("missionContextRouteMarkerExpected={claim}"));
    }
    Ok(())
}

#[test]
#[ignore = "standalone cold markers: configure the Build, one route and its verified Full claim"]
fn installed_mission_context_route_marker_cold_query() -> TestResult {
    let dataset = env::var(DATASET)?;
    let route = ROUTES
        .into_iter()
        .find(|route| route.dataset() == dataset)
        .ok_or("configure one exact mission context route")?;
    let expected: Value = serde_json::from_str(&env::var(EXPECTED)?)?;
    equipment_input::with_archive(|archive| {
        let mode = ProbeMode::MarkersOnly;
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?
                .with_provenance_mode(mode.sdk());
        let parsed = session.parsed(None)?;
        let claim = query::observe(archive, &parsed, route, mode, None, None)?;
        if claim != expected {
            return Err(format!("{dataset}: cold values, markers or scope differ").into());
        }
        print_line(&format!("missionContextRouteMarkerVerified={claim}"));
        Ok(())
    })
}
