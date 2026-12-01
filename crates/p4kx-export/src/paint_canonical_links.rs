// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{PaintPortMatch, PaintTagIndex};
use p4kx_extraction::{CancelToken, FieldOrigin, FieldPath, FieldPathError};

use super::matching::{PaintLinkWitness, ShipPaintMatches};
use super::{PaintCandidate, PaintOwner};
use crate::catalog_v3::tag_catalog::CapturedTags;
use crate::contract::Paint;
use crate::paint_port::{PaintPortPosition, VehicleFacts};
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct PaintLink {
    pub(crate) owner: PaintOwner,
    pub(crate) origin: FieldOrigin,
}

/// One Paint row and the physical owners in the same order as its Ship GUIDs.
#[derive(Debug)]
pub(crate) struct ProjectedPaint {
    pub(crate) row: Paint,
    pub(crate) owners: Vec<PaintOwner>,
}

impl PaintCandidate<'_, '_> {
    pub(crate) fn project_canonical(
        &self,
        matches: &ShipPaintMatches,
        index: &PaintTagIndex<'_>,
        tags: &CapturedTags<'_, '_>,
        vehicles: &[VehicleFacts],
        cancel: Option<&CancelToken>,
    ) -> Result<ProjectedPaint, CatalogError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        let selected_paint = self
            .compatibility_origin
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let mut links = Vec::new();
        matches.visit_fit_with_witnesses(self.tags, self.required_tags, index, |witness| {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            let vehicle = vehicles
                .get(witness.vehicle_index)
                .filter(|vehicle| {
                    vehicle.source_record_index == Some(witness.owner.record_index)
                        && vehicle.ship == witness.owner.guid
                })
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            let origin = vehicle.link_origin(tags, selected_paint, &witness)?;
            links.push(PaintLink {
                owner: witness.owner,
                origin,
            });
            Ok(())
        })?;
        self.project_links(links, cancel)
    }

    pub(crate) fn project_links(
        &self,
        mut links: Vec<PaintLink>,
        cancel: Option<&CancelToken>,
    ) -> Result<ProjectedPaint, CatalogError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        links.sort_by_cached_key(|link| (link.owner.guid.text(), link.owner.record_index));
        let mut row = self.project_ordered(links.iter().map(|link| link.owner));
        let mut owners = Vec::with_capacity(links.len());
        for (index, link) in links.into_iter().enumerate() {
            owners.push(link.owner);
            let mut path = FieldPath::parse("/shipGuids").map_err(path_error)?;
            path.push_index(index).map_err(path_error)?;
            row.field_origins
                .ship_guids
                .insert(path, link.origin)
                .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        }
        Ok(ProjectedPaint { row, owners })
    }
}

impl VehicleFacts {
    fn link_origin(
        &self,
        tags: &CapturedTags<'_, '_>,
        paint: &FieldOrigin,
        witness: &PaintLinkWitness<'_, '_>,
    ) -> Result<FieldOrigin, CatalogError> {
        let port = self.port_origin(witness.port)?;
        link_origin(
            tags,
            paint,
            &self.guid_origin,
            port,
            self.record
                .tags
                .as_ref()
                .map(p4kx_extraction::SourcedValue::origin),
            witness.evidence,
        )
    }

    fn port_origin(
        &self,
        position: PaintPortPosition,
    ) -> Result<&FieldOrigin, ExportAccountingError> {
        let origin = match position {
            PaintPortPosition::Record(ordinal) => self
                .record
                .ports
                .binary_search_by_key(&ordinal, |port| port.ordinal)
                .ok()
                .and_then(|index| self.record.ports.get(index))
                .map(|port| &port.origin),
            PaintPortPosition::VehicleXml(ordinal) => self
                .implementation
                .receipts
                .binary_search_by_key(&ordinal, |port| port.ordinal)
                .ok()
                .and_then(|index| self.implementation.receipts.get(index))
                .map(|port| &port.origin),
        };
        origin.ok_or(ExportAccountingError::ConflictingSourceDatum)
    }
}

pub(crate) fn link_origin(
    tags: &CapturedTags<'_, '_>,
    paint: &FieldOrigin,
    ship: &FieldOrigin,
    port: &FieldOrigin,
    fallback: Option<&FieldOrigin>,
    evidence: &PaintPortMatch<'_>,
) -> Result<FieldOrigin, CatalogError> {
    let ancestry = tags.paint_ancestry_origin(evidence.ancestries())?;
    let ship_tags = if evidence.uses_vehicle_tags() {
        Some(fallback.ok_or(ExportAccountingError::ConflictingSourceDatum)?)
    } else {
        None
    };
    Ok(tags.paint_source_uses().origin_with_origins(
        [paint, ship, port, &ancestry].into_iter().chain(ship_tags),
        true,
    )?)
}

fn path_error(error: FieldPathError) -> CatalogError {
    match error {
        FieldPathError::Allocation(source) => CatalogError::SourceUseAllocation(source),
        _ => ExportAccountingError::CounterOverflow.into(),
    }
}
