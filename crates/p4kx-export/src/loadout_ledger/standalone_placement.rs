// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Attachment, EntityNode, LoadoutEntry, PortNode};
use p4kx_extraction::{FieldOrigin, SharedFieldOrigin, SourceUse, SourceUseRole, SourcedValue};

use super::Capture;
use super::attachment_values;
use super::outcome_origin::LoadoutOutcomeEvidence;
use super::supplier_origins::SupplierOrigins;
use crate::catalog_query_session;
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct LoadoutPlacementOrigins {
    pub(crate) port: FieldOrigin,
    pub(crate) guid: FieldOrigin,
    pub(crate) class_name: FieldOrigin,
    pub(crate) cargo_grid_selection: Option<FieldOrigin>,
    pub(crate) docked_vehicle: Option<FieldOrigin>,
    pub(crate) supplied_by: Option<SupplierOrigins>,
    pub(crate) origin: Option<FieldOrigin>,
    pub(crate) unresolved: Option<LoadoutOutcomeEvidence>,
}

struct RouteOrigins {
    name: FieldOrigin,
    selection: SharedFieldOrigin,
}

impl Capture<'_> {
    pub(crate) fn standalone_placement_origins(
        &self,
        entry: &LoadoutEntry<'_>,
        route: &[&PortNode],
        cargo_admission: Option<FieldOrigin>,
    ) -> Result<LoadoutPlacementOrigins, CatalogError> {
        catalog_query_session::checkpoint(self.cancel.as_ref())?;
        let port = entry.port();
        let values = self.standalone_attachment_values(port.attachment())?;
        if values.guid.value().map(|guid| guid.0) != entry.guid()
            || values.class_name.value().map(String::as_str) != entry.class_name()
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let RouteOrigins { name, selection } = self.route_origins(route)?;
        let cargo_grid_selection = self.cargo_grid_selection(port, &selection, cargo_admission)?;
        let supplied_by = self.standalone_supplier_origins(port, &selection)?;
        let origin = supplied_by
            .as_ref()
            .map(|supplier| supplier.declaration.clone());
        Ok(LoadoutPlacementOrigins {
            port: name,
            guid: self.name_sources.origin_with_shared_origins(
                &selection,
                [values.guid.origin()],
                true,
            )?,
            class_name: self.name_sources.origin_with_shared_origins(
                &selection,
                [values.class_name.origin()],
                true,
            )?,
            cargo_grid_selection,
            docked_vehicle: self.docked_vehicle_origin(port, &selection)?,
            supplied_by,
            origin,
            unresolved: self.standalone_unresolved_origin(
                port.attachment(),
                &values,
                &selection,
            )?,
        })
    }

    fn cargo_grid_selection(
        &self,
        port: &PortNode,
        route: &SharedFieldOrigin,
        admission: Option<FieldOrigin>,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let Some(admission) = admission else {
            return Ok(None);
        };
        let Attachment::Entity(child) = port.attachment() else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        let target = self
            .name_sources
            .origin(&self.target_selectors(child)?, true);
        Ok(Some(self.name_sources.origin_with_shared_origins(
            route,
            [&admission, &target],
            true,
        )?))
    }

    fn route_origins(&self, route: &[&PortNode]) -> Result<RouteOrigins, CatalogError> {
        let (_, parents) = route
            .split_last()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let mut ancestor_uses = Vec::new();
        for parent in parents {
            if let Attachment::Entity(child) = parent.attachment() {
                ancestor_uses.extend(self.target_selectors(child)?);
            }
        }
        let mut names = Vec::new();
        let mut name_selectors = Vec::new();
        for port in route {
            let proof = self.port_name_proof(port.name(), port.name_proof())?;
            if let Some(proof) = &proof {
                name_selectors.extend(proof.selector_inputs()?.0);
            }
            names.push(self.port_name(port.name(), proof.as_ref())?);
        }
        // The route records selected nodes, while precedence can also depend on absent choices.
        let ancestors = self.name_sources.origin(&ancestor_uses, false);
        Ok(RouteOrigins {
            name: self.name_sources.origin_with_origins(
                names.iter().map(SourcedValue::origin).chain([&ancestors]),
                true,
            )?,
            selection: self.name_sources.shared_origin_with_origins(
                [&self.name_sources.origin(&name_selectors, true), &ancestors],
                true,
            )?,
        })
    }

    pub(crate) fn target_selectors(
        &self,
        child: &EntityNode,
    ) -> Result<Vec<SourceUse>, CatalogError> {
        let Some(index) = child.record_index() else {
            return Ok(Vec::new());
        };
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let (_, proof) =
            self.attachment_identity(child.guid(), index, child.attachment_target())?;
        if child
            .attachment_target()
            .is_some_and(|target| target.selection().is_some())
        {
            attachment_values::reference_selectors(&input.origins().dataforge, &proof.source_uses)
        } else {
            Ok(proof
                .source_uses
                .into_iter()
                .filter(|used| used.role() == SourceUseRole::Selector)
                .collect())
        }
    }

    fn docked_vehicle_origin(
        &self,
        port: &PortNode,
        placement: &SharedFieldOrigin,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let Attachment::Entity(child) = port.attachment() else {
            return Ok(None);
        };
        if !child.is_docked_vehicle() {
            return Ok(None);
        }
        let Some(index) = child.record_index() else {
            return Ok(Some(self.name_sources.origin_with_shared(
                placement,
                &[],
                true,
            )?));
        };
        let classification = self.cargo_type_origin(index)?;
        let attachment = self
            .name_sources
            .origin(&self.target_selectors(child)?, true);
        Ok(Some(self.name_sources.origin_with_shared_origins(
            placement,
            [&classification, &attachment],
            true,
        )?))
    }
}
