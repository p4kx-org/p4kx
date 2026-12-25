// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_assembly::{PaintPortMatch, PaintTagIndex};
use p4kx_extraction::{CancelToken, EvidenceMode, SourceEvidenceError};

use super::{PaintCandidate, PaintLink, ProjectedPaint};
use crate::catalog_query_session;

use crate::guid_text::CatalogGuid;
use crate::paint_port::{PaintPort, PaintPortPosition, VehicleFacts};
use crate::{CatalogError, ExportAccountingError};

#[path = "paint_matching_witness.rs"]
mod witness;
pub(super) use witness::PaintLinkWitness;

#[cfg(test)]
#[path = "paint_matching_tests.rs"]
mod tests;

/// Identity of a physical participant in one paint compatibility decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PaintOwner {
    pub(crate) record_index: u32,
    pub(crate) guid: CatalogGuid,
}

/// Ships grouped by their effective ports and tags.
#[derive(Default)]
pub(crate) struct ShipPaintMatches {
    groups: HashMap<ShipPorts, Vec<ShipPaintMember>>,
}

struct ShipPaintMember {
    owner: PaintOwner,
    vehicle_index: usize,
    positions: Box<[PaintPortPosition]>,
}

impl ShipPaintMatches {
    pub(crate) fn read(vehicles: &[VehicleFacts]) -> Result<Self, ExportAccountingError> {
        let mut matches = Self::default();
        for (index, vehicle) in vehicles.iter().enumerate() {
            matches.add_observed(index, vehicle)?;
        }
        Ok(matches)
    }

    fn add_observed(
        &mut self,
        vehicle_index: usize,
        vehicle: &VehicleFacts,
    ) -> Result<(), ExportAccountingError> {
        let record_index = vehicle
            .source_record_index
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let xml = &vehicle.implementation;
        if xml.ports.len() != xml.receipts.len() {
            return Err(ExportAccountingError::ConflictingSourceDatum);
        }
        let record = vehicle
            .record
            .ports
            .iter()
            .map(|port| (port.value.clone(), PaintPortPosition::Record(port.ordinal)));
        let xml = xml.ports.iter().zip(&xml.receipts).map(|(value, receipt)| {
            (
                value.clone(),
                PaintPortPosition::VehicleXml(receipt.ordinal),
            )
        });
        let mut occurrences: Vec<_> = record.chain(xml).collect();
        if occurrences.is_empty() {
            return Ok(());
        }
        occurrences.sort_unstable();
        occurrences.dedup_by(|left, right| left.0 == right.0);
        let (ports, positions): (Vec<_>, Vec<_>) = occurrences.into_iter().unzip();
        let tags = vehicle
            .record
            .tags
            .as_ref()
            .and_then(p4kx_extraction::SourcedValue::value)
            .cloned()
            .unwrap_or_default();
        self.groups
            .entry(ShipPorts { ports, tags })
            .or_default()
            .push(ShipPaintMember {
                owner: PaintOwner {
                    record_index,
                    guid: vehicle.ship,
                },
                vehicle_index,
                positions: positions.into_boxed_slice(),
            });
        Ok(())
    }
}

/// The port and tag signature used to share compatibility work across ships.
#[derive(Debug, PartialEq, Eq, Hash)]
struct ShipPorts {
    ports: Vec<PaintPort>,
    tags: Vec<String>,
}

pub(crate) struct PaintRequirements {
    offered: Vec<String>,
    required: Vec<String>,
}

impl PaintRequirements {
    pub(crate) fn new(tags: &[&str], required_tags: &[&str]) -> Self {
        Self {
            offered: lower_tags(tags),
            required: lower_tags(required_tags),
        }
    }

    pub(crate) fn accepts(
        &self,
        port: &PaintPort,
        ship_tags: &[String],
        index: &PaintTagIndex<'_>,
    ) -> bool {
        port.accepts(&self.offered, &self.required, ship_tags, index)
    }

    pub(crate) fn match_port<'tree>(
        &self,
        port: &PaintPort,
        ship_tags: &[String],
        index: &PaintTagIndex<'tree>,
    ) -> Option<PaintPortMatch<'tree>> {
        port.match_with_ancestry(&self.offered, &self.required, ship_tags, index)
    }
}

fn lower_tags(tags: &[&str]) -> Vec<String> {
    tags.iter().map(|tag| tag.to_ascii_lowercase()).collect()
}

/// Physical Ship owners sharing the same effective port and tag values.
#[derive(Default)]
pub(crate) struct PaintValueMatches {
    groups: HashMap<ShipPorts, Vec<PaintOwner>>,
}

impl PaintValueMatches {
    pub(crate) fn add(&mut self, owner: PaintOwner, mut ports: Vec<PaintPort>, tags: Vec<String>) {
        ports.sort_unstable();
        ports.dedup();
        self.groups
            .entry(ShipPorts { ports, tags })
            .or_default()
            .push(owner);
    }

    pub(crate) fn project(
        &self,
        paint: &PaintCandidate<'_, '_>,
        index: &PaintTagIndex<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ProjectedPaint, CatalogError> {
        if paint.item_guid_origin.evidence_mode() != EvidenceMode::ValuesOnly {
            return Err(SourceEvidenceError::ForeignEvidence.into());
        }
        let requirements = PaintRequirements::new(paint.tags, paint.required_tags);
        let mut links = Vec::new();
        for (group, ships) in &self.groups {
            catalog_query_session::checkpoint(cancel)?;
            if group
                .ports
                .iter()
                .any(|port| requirements.accepts(port, &group.tags, index))
            {
                links.extend(ships.iter().map(|&owner| PaintLink {
                    owner,
                    origin: paint.item_guid_origin.clone(),
                }));
            }
        }
        paint.project_links(links, cancel)
    }
}
