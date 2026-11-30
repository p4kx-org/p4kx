// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ptr;

use p4kx_assembly::{Attachment, EntityNode, LoadoutEntry, PortNode};
use p4kx_extraction::FieldOrigin;

use super::cargo_admission::CargoAdmission;

use crate::loadout::ledger::{Capture, LoadoutPlacementOrigins};
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct StandaloneLoadoutCapture<'read, 'source> {
    capture: &'read Capture<'source>,
    origins: Result<Vec<LoadoutPlacementOrigins>, CatalogError>,
}

impl<'read, 'source> StandaloneLoadoutCapture<'read, 'source> {
    pub(crate) const fn new(capture: &'read Capture<'source>) -> Self {
        Self {
            capture,
            origins: Ok(Vec::new()),
        }
    }

    pub(super) fn observe(&mut self, root: &EntityNode, entries: &[LoadoutEntry<'_>]) {
        let mut origins = Vec::with_capacity(entries.len());
        let mut entries = entries.iter();
        let mut status = Ok(());
        root.visit_ports(|_, route| {
            if status.is_err()
                || !route
                    .last()
                    .is_some_and(|port| !matches!(port.attachment(), Attachment::Empty))
            {
                return;
            }
            let Some(entry) = entries
                .next()
                .filter(|entry| exact_route(root, entry, route))
            else {
                status = Err(ExportAccountingError::ConflictingSourceDatum.into());
                return;
            };
            status = self
                .placement_origins(entry, route)
                .map(|origin| origins.push(origin));
        });
        self.origins = status.and_then(|()| {
            if entries.next().is_some() {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            Ok(origins)
        });
    }

    fn placement_origins(
        &self,
        entry: &LoadoutEntry<'_>,
        route: &[&PortNode],
    ) -> Result<LoadoutPlacementOrigins, CatalogError> {
        let admission = self.cargo_grid_admission(entry)?;
        self.capture
            .standalone_placement_origins(entry, route, admission)
    }

    fn cargo_grid_admission(
        &self,
        entry: &LoadoutEntry<'_>,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let Some(node) = entry.entity() else {
            return Ok(None);
        };
        let admission = CargoAdmission::of(node);
        if !matches!(admission, CargoAdmission::Grid) {
            return Ok(None);
        }
        let mut origins = Vec::new();
        admission.observe(self.capture, node, &mut origins)?;
        let (input, _) = self.capture.cargo_context()?;
        let uses = &input.origins().uses;
        Ok(Some(uses.origin_with_origins(&origins, true)?))
    }

    pub(crate) fn finish(self) -> Result<Vec<LoadoutPlacementOrigins>, CatalogError> {
        self.origins
    }
}

fn exact_route(root: &EntityNode, entry: &LoadoutEntry<'_>, route: &[&PortNode]) -> bool {
    let Some(positions) = entry.port_ordinals() else {
        return false;
    };
    if positions.len() != route.len()
        || !route
            .last()
            .is_some_and(|port| ptr::eq(*port, entry.port()))
    {
        return false;
    }
    let mut siblings = root.ports();
    for (&position, &port) in positions.iter().zip(route) {
        if !siblings
            .get(position)
            .is_some_and(|original| ptr::eq(original, port))
        {
            return false;
        }
        siblings = match port.attachment() {
            Attachment::Entity(child) => child.ports(),
            Attachment::Empty => port.nested(),
            Attachment::Unresolved(_) => &[],
        };
    }
    true
}
