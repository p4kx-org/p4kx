// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{PaintPortMatch, PaintTagIndex};

use super::{PaintOwner, PaintRequirements, ShipPaintMatches};
use crate::ExportAccountingError;
use crate::paint_port::PaintPortPosition;

/// One admitted physical owner and the compatibility inputs its first matching port used.
pub(crate) struct PaintLinkWitness<'site, 'tree> {
    pub(crate) owner: PaintOwner,
    pub(crate) vehicle_index: usize,
    pub(crate) port: PaintPortPosition,
    pub(crate) evidence: &'site PaintPortMatch<'tree>,
}

impl ShipPaintMatches {
    pub(crate) fn visit_fit_with_witnesses<'tree>(
        &self,
        tags: &[&str],
        required: &[&str],
        index: &PaintTagIndex<'tree>,
        mut visit: impl FnMut(PaintLinkWitness<'_, 'tree>) -> Result<(), crate::CatalogError>,
    ) -> Result<(), crate::CatalogError> {
        let paint = PaintRequirements::new(tags, required);
        for (group, ships) in &self.groups {
            let accepted: Vec<_> = group
                .ports
                .iter()
                .map(|port| paint.match_port(port, &group.tags, index))
                .collect();
            if accepted.iter().all(Option::is_none) {
                continue;
            }
            for ship in ships {
                if ship.positions.len() != accepted.len() {
                    return Err(ExportAccountingError::ConflictingSourceDatum.into());
                }
                let (port, evidence) = ship
                    .positions
                    .iter()
                    .copied()
                    .zip(&accepted)
                    .filter_map(|(port, evidence)| {
                        evidence.as_ref().map(|evidence| (port, evidence))
                    })
                    .min_by_key(|(port, _)| *port)
                    .ok_or(ExportAccountingError::MissingFieldInspection)?;
                visit(PaintLinkWitness {
                    owner: ship.owner,
                    vehicle_index: ship.vehicle_index,
                    port,
                    evidence,
                })?;
            }
        }
        Ok(())
    }
}
