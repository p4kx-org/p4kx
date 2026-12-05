// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::equipment::weapon_animation_sources::WeaponAnimationSourcesSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_extraction::{Archive, SourceValueState};
use serde::Serialize;
use serde_json::{Value, json};

use super::super::{wire_row, with_bound_measurement_from_producer};
use super::{
    BoundMeasurement, Counts, OrderedRows, RetainedMarkerEvidence, StreamedRowPaths, TestResult,
    fingerprint,
};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_weapon_graph_marker_test.rs"]
mod tests;

const PLAYER: &str = "/definitions/weaponAnimationSources/player";
#[derive(Clone, Copy)]
enum GraphArray {
    ActorBindings,
    Controllers,
    Databases,
    TagDefinitions,
    Scopes,
    Branches,
    FragmentSelectors,
}

const ARRAYS: [GraphArray; 7] = [
    GraphArray::ActorBindings,
    GraphArray::Controllers,
    GraphArray::Databases,
    GraphArray::TagDefinitions,
    GraphArray::Scopes,
    GraphArray::Branches,
    GraphArray::FragmentSelectors,
];

impl GraphArray {
    const fn path(self) -> &'static str {
        match self {
            Self::ActorBindings => "/definitions/weaponAnimationSources/actorBindings",
            Self::Controllers => "/definitions/weaponAnimationSources/controllers",
            Self::Databases => "/definitions/weaponAnimationSources/databases",
            Self::TagDefinitions => "/definitions/weaponAnimationSources/tagDefinitions",
            Self::Scopes => "/definitions/weaponAnimationSources/scopes",
            Self::Branches => "/definitions/weaponAnimationSources/branches",
            Self::FragmentSelectors => "/definitions/weaponAnimationSources/fragmentSelectors",
        }
    }
}
const PRODUCER: &str = "P4KX_WEAPON_ANIMATION_GRAPH_CATALOG_PRODUCER_REVISION";
const EXPECTED: &str = "P4KX_WEAPON_ANIMATION_GRAPH_MARKER_EXPECTED";

struct RetainedGraph {
    player: Value,
    arrays: [OrderedRows; ARRAYS.len()],
}

impl RetainedGraph {
    fn new(player: &impl Serialize) -> TestResult<Self> {
        let mut arrays = std::array::from_fn(|_| OrderedRows::in_wire_order());
        for rows in &mut arrays {
            rows.use_marker_projection()?;
        }
        Ok(Self {
            player: wire_row(player)?,
            arrays,
        })
    }

    fn observe_row(&mut self, array: usize, row: &impl Serialize) -> TestResult {
        self.arrays
            .get_mut(array)
            .ok_or("unknown animation graph comparison array")?
            .append_row(fingerprint(wire_row(row)?)?)
    }

    fn compare(self, measurement: &BoundMeasurement) -> TestResult<Counts<{ ARRAYS.len() }>> {
        let evidence = RetainedMarkerEvidence {
            rows: self.arrays.map(OrderedRows::finish),
            members: &[(PLAYER, &self.player)],
            texts: None,
        };
        measurement.verify_retained_marker_scope(
            StreamedRowPaths::Arrays(ARRAYS.map(GraphArray::path)),
            [DatasetAvailability::Available; ARRAYS.len()],
            evidence,
            |_| {},
            |catalog| {
                catalog
                    .pointer(PLAYER)
                    .ok_or("missing retained Player selector")?;
                Ok(())
            },
        )
    }
}

struct ObservedGraph {
    retained: Option<RetainedGraph>,
    markers: Rows,
    counts: [usize; ARRAYS.len()],
}

impl ObservedGraph {
    fn array(&mut self, array: GraphArray, rows: &[impl Serialize]) -> TestResult {
        let index = array as usize;
        for row in rows {
            if let Some(retained) = &mut self.retained {
                retained.observe_row(index, row)?;
            }
            self.markers.observe_row(row)?;
        }
        *self
            .counts
            .get_mut(index)
            .ok_or("unknown animation graph count")? = rows.len();
        Ok(())
    }
}

fn verify_graph_scope(
    archive: &Archive,
    snapshot: &WeaponAnimationSourcesSnapshot<'_>,
) -> TestResult {
    let graph = &snapshot.graph_coverage;
    let dependencies = &snapshot.dependency_coverage;
    if snapshot.build.is_none()
        || snapshot.build != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || graph.player_state != Some(SourceValueState::Present)
        || !dependencies.is_complete()
    {
        return Err(format!(
            "incomplete original Mannequin graph: availability={:?} playerState={:?} failedRecords={} failedEntries={} incompleteRecords={} incompleteFields={} directoryComplete={} incompletePlayerComponents={} incompleteScopes={}",
            snapshot.availability,
            graph.player_state,
            dependencies.failed_records().len(),
            dependencies.failed_entries().len(),
            dependencies.incomplete_records().len(),
            dependencies.incomplete_fields(),
            dependencies.directory_complete(),
            graph.incomplete_player_components,
            graph.incomplete_scopes,
        )
        .into());
    }
    let player_count = snapshot
        .sources
        .player
        .as_ref()
        .and_then(|player| player.value())
        .map_or(0, Vec::len);
    if player_count == 0 || player_count != graph.player_candidates {
        return Err("the original Player selector lacks complete physical owner coverage".into());
    }
    Ok(())
}

struct Proof {
    retained: Option<RetainedGraph>,
    marker_claim: Value,
}

fn inspect_graph(
    archive: &Archive,
    snapshot: &WeaponAnimationSourcesSnapshot<'_>,
    retain: bool,
) -> TestResult<Proof> {
    verify_graph_scope(archive, snapshot)?;
    let mut observed = ObservedGraph {
        retained: retain
            .then(|| RetainedGraph::new(&snapshot.sources.player))
            .transpose()?,
        markers: Rows::new(ProbeMode::MarkersOnly, Workload::Verification)?,
        counts: [0; ARRAYS.len()],
    };
    observed
        .markers
        .observe_inventory(&snapshot.source_inventory)?;
    let authored = &snapshot.sources;
    observed.markers.observe_row(&authored.player)?;
    observed.array(GraphArray::ActorBindings, &authored.actor_bindings)?;
    observed.array(GraphArray::Controllers, &authored.controllers)?;
    observed.array(GraphArray::Databases, &authored.databases)?;
    observed.array(GraphArray::TagDefinitions, &authored.tag_definitions)?;
    observed.array(GraphArray::Scopes, &authored.scopes)?;
    observed.array(GraphArray::Branches, &authored.branches)?;
    observed.array(GraphArray::FragmentSelectors, &authored.fragment_selectors)?;
    let build = archive.build().ok_or("the original Archive has no Build")?;
    let graph = &snapshot.graph_coverage;
    let scope = json!({
        "build": [build.change_number(), build.version(), build.branch(), build.build_id()],
        "availability": snapshot.availability,
        "arrayPaths": ARRAYS.map(GraphArray::path),
        "rows": observed.counts,
        "playerState": graph.player_state,
        "playerCandidates": graph.player_candidates,
        "incompletePlayerComponents": graph.incomplete_player_components,
        "incompleteScopes": graph.incomplete_scopes,
        "unresolvedControllers": graph.unresolved_controllers,
        "unresolvedDatabases": graph.unresolved_databases,
        "unresolvedBranches": graph.unresolved_branches,
        "cyclicBranches": graph.cyclic_branches,
    });
    let evidence = observed.markers.finish(&scope)?;
    let [values, markers, coverage] = evidence.value_marker_digests();
    let marker_claim = json!({
        "scope": scope,
        "valuesSha256": values,
        "triStateSha256": markers,
        "scopeCoverageSha256": coverage,
    });
    Ok(Proof {
        retained: observed.retained,
        marker_claim,
    })
}

fn read_graph(archive: &Archive, retain: bool) -> TestResult<Proof> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    session.with_player_weapon_animation_sources(None, |snapshot| {
        inspect_graph(archive, &snapshot, retain)
    })?
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal Full producer"]
fn installed_weapon_animation_graph_matches_one_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    let (counts, marker_claim) =
        with_bound_measurement_from_producer(&producer, |archive, measurement| {
            let Proof {
                retained,
                marker_claim,
            } = read_graph(archive, true)?;
            let counts = retained
                .ok_or("the marker query lacks its ordered graph rows")?
                .compare(measurement)?;
            Ok((counts, marker_claim))
        })?;
    print_line(&format!(
        "Weapon animation graph retained parity: arrays={:?} sourceUses={} physicalSources={}",
        counts.rows, counts.source_uses, counts.physical_sources,
    ));
    print_line(&format!(
        "weaponAnimationGraphMarkerExpected={marker_claim}"
    ));
    Ok(())
}

#[test]
#[ignore = "standalone cold Marker graph: configure the installed Build and verified Full claim"]
fn installed_weapon_animation_graph_marker_cold_query() -> TestResult {
    let expected: Value = serde_json::from_str(&env::var(EXPECTED)?)?;
    equipment_input::with_archive(|archive| {
        let Proof { marker_claim, .. } = read_graph(archive, false)?;
        if marker_claim != expected {
            return Err("the Marker animation graph values, markers or coverage differ".into());
        }
        Ok(())
    })?;
    print_line(&format!("weaponAnimationGraphMarkerVerified={expected}"));
    Ok(())
}
