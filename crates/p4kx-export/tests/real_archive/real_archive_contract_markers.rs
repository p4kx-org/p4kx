// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::contract_template_context::ContractTemplateContextSnapshot;
use p4kx_export::catalog_queries::mission_broker_context::MissionBrokerContextSnapshot;
use p4kx_export::catalog_queries::{
    ContractSnapshot, EntitySpawnPool, LocationQuery, PublishedNpcPool, ShipSpawnPool,
};
use serde::Serialize;

use super::{OrderedRows, PATHS, RowDigest, TestResult, fingerprint, pools, wire_row};
use crate::real_archive_catalog_table_parity as parity;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Sequence {
    rows: usize,
    sha256: String,
}

impl Sequence {
    pub(super) fn read(rows: &OrderedRows, count: usize) -> TestResult<Self> {
        Ok(Self {
            rows: count,
            sha256: parity::hex_digest(rows.sequence_digest())?,
        })
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(in super::super) struct Markers(BTreeMap<&'static str, Sequence>);

impl Markers {
    pub(super) fn from_pools(rows: [Sequence; 4]) -> Self {
        Self(pools::PATHS.into_iter().zip(rows).collect())
    }

    pub(super) fn add_projections(&mut self, rows: [Sequence; 2]) {
        self.0.extend(PATHS.into_iter().zip(rows));
    }
}

pub(super) fn digest(rows: &[impl Serialize]) -> TestResult<(RowDigest, Sequence)> {
    let ordered = observe(rows)?;
    let sequence = Sequence::read(&ordered, rows.len())?;
    Ok((ordered.finish(), sequence))
}

fn observe(rows: &[impl Serialize]) -> TestResult<OrderedRows> {
    let mut ordered = OrderedRows::in_wire_order();
    ordered.use_marker_projection()?;
    for row in rows {
        ordered.append_row(fingerprint(wire_row(row)?)?)?;
    }
    Ok(ordered)
}

fn sequence(rows: &[impl Serialize]) -> TestResult<Sequence> {
    Sequence::read(&observe(rows)?, rows.len())
}

fn pool_markers(
    entities: &[EntitySpawnPool],
    npcs: &[PublishedNpcPool],
    ships: &[ShipSpawnPool],
    locations: &[LocationQuery],
) -> TestResult<Markers> {
    Ok(Markers::from_pools([
        sequence(entities)?,
        sequence(npcs)?,
        sequence(ships)?,
        sequence(locations)?,
    ]))
}

pub(in super::super) fn templates(
    snapshot: &ContractTemplateContextSnapshot<'_>,
) -> TestResult<Markers> {
    pool_markers(
        &snapshot.entity_spawns,
        &snapshot.npc_spawns,
        &snapshot.ship_spawns,
        &snapshot.location_queries,
    )
}

pub(in super::super) fn brokers(
    snapshot: &MissionBrokerContextSnapshot<'_>,
) -> TestResult<Markers> {
    pool_markers(
        &snapshot.entity_spawns,
        &snapshot.npc_spawns,
        &snapshot.ship_spawns,
        &snapshot.location_queries,
    )
}

pub(in super::super) fn contracts(snapshot: &ContractSnapshot<'_>) -> TestResult<Markers> {
    let mut markers = pool_markers(
        &snapshot.entity_spawns,
        &snapshot.npc_spawns,
        &snapshot.ship_spawns,
        &snapshot.location_queries,
    )?;
    markers.add_projections([
        sequence(&snapshot.rows)?,
        sequence(&snapshot.mission_titles)?,
    ]);
    Ok(markers)
}
