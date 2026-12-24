// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_assembly::{
    Attachment, Entities, EntityNode, LoadoutError, LoadoutRecordReader, PortDefinition, PortNode,
    PortSource, VehiclePortSelection,
};
use p4kx_extraction::{Archive, CancelToken, SourcedValue};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{AuthoredEntryPath, OriginalDatum};
use crate::contract_loadout::{EntityKind, LoadoutPort};
use crate::guid_text::CatalogGuid;
use crate::loadout::alignment::{AlignmentLookup, AlignmentMode, LoadoutAlignment};
use crate::loadout::issue_reporting::{
    LoadoutIssueReporting, ReducedIssueCollector, ReportableLoadoutIssues,
};
use crate::loadout::ledger::{Capture, MountFlagCapture, VehiclePortRead};
use crate::loadout_port_values::{Declarations, LoadoutPortValues};
use crate::{CatalogError, ExportAccountingError};

const VEHICLE_SOURCE: &str = "vehicle";

#[derive(Clone, Copy)]
enum Projection<'scope, 'input> {
    Checked(&'scope Capture<'input>),
    Values(&'scope LoadoutPortValues<'scope>),
}

/// Turns the tree of an Entity into catalog ports and collects the codes of the issues found.
pub(crate) struct PortReader<'rows> {
    issues: BTreeSet<&'static str>,
    raw_mount_flags: bool,
    alignment: Option<&'rows mut dyn AlignmentLookup>,
    archive: Option<&'rows Archive>,
    reduced_issues: Option<ReducedIssueCollector<'rows>>,
}

impl<'rows> PortReader<'rows> {
    pub(crate) const fn new() -> Self {
        Self {
            issues: BTreeSet::new(),
            raw_mount_flags: false,
            alignment: None,
            archive: None,
            reduced_issues: None,
        }
    }

    pub(crate) const fn with_alignment(
        alignment: &'rows mut dyn AlignmentLookup,
        archive: &'rows Archive,
        entities: &'rows Entities<'rows>,
        issue_reporting: LoadoutIssueReporting,
    ) -> Self {
        Self {
            issues: BTreeSet::new(),
            raw_mount_flags: false,
            alignment: Some(alignment),
            archive: Some(archive),
            reduced_issues: ReducedIssueCollector::for_reporting(entities, issue_reporting),
        }
    }

    pub(crate) fn reportable_issues(
        &mut self,
        root: EntityKind,
        node: &EntityNode,
        capture: &Capture<'_>,
    ) -> Result<Option<ReportableLoadoutIssues>, CatalogError> {
        if self.issues.is_empty() {
            return Ok(None);
        }
        self.reduced_issues.as_mut().zip(self.archive).map_or_else(
            || Ok(None),
            |(reduced, archive)| reduced.finish(root, node, archive, capture),
        )
    }

    /// Returns the codes of the issues found so far, sorted, and forgets them.
    pub(crate) fn take_issues(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.issues).into_iter().collect()
    }

    /// Reduced coverage must inspect even a portless Item when resolution raised an issue.
    pub(crate) const fn retains_portless_item(&self, issues: &[&str]) -> bool {
        self.reduced_issues.is_some() && !issues.is_empty()
    }

    pub(crate) fn finish_owner(&mut self) -> Result<(), CatalogError> {
        self.alignment
            .as_deref_mut()
            .map_or(Ok(()), AlignmentLookup::finish_owner)
    }

    pub(crate) fn root_ports(
        &mut self,
        node: &EntityNode,
        capture: &Capture<'_>,
        root: EntityKind,
    ) -> Result<Vec<LoadoutPort>, CatalogError> {
        self.raw_mount_flags = root == EntityKind::Ship && capture.observes_raw_flags();
        self.ports(node, Projection::Checked(capture))
    }

    pub(crate) fn values(
        node: &EntityNode,
        input: &OriginalCatalogInput<'_, '_>,
        records: &dyn LoadoutRecordReader,
        alignment: &'rows mut dyn AlignmentLookup,
        mount_flags: MountFlagCapture,
        cancel: Option<&CancelToken>,
    ) -> Result<(Vec<LoadoutPort>, Vec<&'static str>), CatalogError> {
        let values = LoadoutPortValues::new(input, records, mount_flags, cancel);
        let mut reader = Self {
            alignment: Some(alignment),
            ..Self::new()
        };
        let ports = reader.ports(node, Projection::Values(&values))?;
        Ok((ports, reader.take_issues()))
    }

    /// Returns the ports of `node` as catalog ports: the ports of its tree, which ends with the
    /// item ports only its vehicle implementation declares, listed with the source `vehicle`.
    /// Parts sharing a name all take the item port of the first, as the tree does.
    fn ports(
        &mut self,
        node: &EntityNode,
        projection: Projection<'_, '_>,
    ) -> Result<Vec<LoadoutPort>, CatalogError> {
        self.issues
            .extend(node.issues().iter().map(LoadoutError::kind));
        let mut vehicle = VehiclePortRead::new(self.archive, node.record_index(), node.vehicle());
        let mut declarations = Declarations::default();
        node.ports()
            .iter()
            .map(|port| self.read_port(port, &mut vehicle, &mut declarations, projection))
            .collect()
    }

    fn read_port<'scope>(
        &mut self,
        port: &PortNode,
        vehicle: &mut VehiclePortRead<'_>,
        declarations: &mut Declarations<'scope>,
        projection: Projection<'scope, '_>,
    ) -> Result<LoadoutPort, CatalogError> {
        let selected = vehicle.select(port.name());
        let xml = selected.as_ref();
        let (source, visibility) = match (port.source(), xml.map(VehiclePortSelection::port)) {
            (PortSource::Empty, Some(own)) => (VEHICLE_SOURCE, own.visibility().code()),
            (PortSource::Empty, None) => (VEHICLE_SOURCE, port.visibility().code()),
            (source, _) => (source.code(), port.visibility().code()),
        };
        let mut shape = match projection {
            Projection::Checked(capture) => {
                self.checked_port(port, vehicle, xml, visibility, capture)?
            }
            Projection::Values(values) => {
                let alignment = self
                    .alignment
                    .as_deref_mut()
                    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
                values.read(port, declarations, xml, visibility, alignment)?
            }
        };
        shape.source = source;
        match port.attachment() {
            Attachment::Empty => {
                let mut nested_vehicle = VehiclePortRead::new(self.archive, None, None);
                shape.ports = port
                    .nested()
                    .iter()
                    .map(|child| {
                        self.read_port(child, &mut nested_vehicle, declarations, projection)
                    })
                    .collect::<Result<_, _>>()?;
            }
            Attachment::Entity(child) => {
                shape.docked_vehicle = child.is_docked_vehicle();
                shape.attachment_port_inventory_complete = child.issues().is_empty();
                if child.is_expanded() {
                    if let Some(reduced) = &mut self.reduced_issues {
                        reduced.observe_child(child);
                    }
                    shape.ports = self.ports(child, projection)?;
                }
            }
            Attachment::Unresolved(unresolved) => {
                self.issues.insert(unresolved.error().kind());
                shape.unresolved = Some(unresolved.error().kind());
            }
        }
        Ok(shape)
    }

    fn checked_port(
        &mut self,
        port: &PortNode,
        vehicle: &mut VehiclePortRead<'_>,
        xml: Option<&VehiclePortSelection<'_>>,
        visibility_code: &'static str,
        capture: &Capture<'_>,
    ) -> Result<LoadoutPort, CatalogError> {
        let name_proof = capture.port_name_proof(port.name(), port.name_proof())?;
        let name = capture.port_name(port.name(), name_proof.as_ref())?;
        let shape = read_shape(
            port.definition(),
            xml,
            name,
            name_proof.as_ref(),
            capture,
            vehicle,
            self.raw_mount_flags
                && matches!(port.attachment(), Attachment::Entity(child) if !child.is_docked_vehicle()),
        )?;
        let visibility = if shape.visibility.value().is_some() {
            shape.visibility
        } else {
            capture.port_visibility(
                visibility_code,
                xml,
                name_proof.as_ref(),
                port.definition().map(|_| &shape.flags),
                vehicle,
            )?
        };
        let (source_constraints, target) = if let Some(index) = self.alignment.as_deref_mut() {
            let captured = LoadoutAlignment::read(port, index, AlignmentMode::Checked(capture))?;
            (captured.alignment, captured.target)
        } else {
            let target = match port.attachment() {
                Attachment::Entity(child) => capture.attached_target(child)?,
                Attachment::Empty | Attachment::Unresolved(_) => None,
            };
            (LoadoutAlignment::default(), target)
        };
        let mut shape = LoadoutPort {
            name_proof,
            visibility,
            source_constraints,
            authored_target: capture.authored_target(port.attachment())?,
            ..shape
        };
        self.read_attachment(port, &mut shape, capture, target)?;
        Ok(shape)
    }

    fn read_attachment(
        &mut self,
        port: &PortNode,
        shape: &mut LoadoutPort,
        capture: &Capture<'_>,
        target: Option<OriginalDatum<CatalogGuid>>,
    ) -> Result<(), CatalogError> {
        match port.attachment() {
            Attachment::Empty => {
                if let Some(origin) = capture.empty_docking_origin(shape.name_proof.as_ref())? {
                    shape.field_origins.docked_vehicle = origin;
                }
            }
            Attachment::Entity(child) => {
                let values = capture.attached_values(child, target)?;
                shape.item_guid = values.guid;
                shape.item_class_name = values.class_name;
                if let Some(origin) =
                    capture.attached_docking_origin(child, &shape.source_constraints)?
                {
                    shape.field_origins.docked_vehicle = origin;
                }
            }
            Attachment::Unresolved(unresolved) => {
                let (values, docking_origin) = capture.unresolved_attachment_values(unresolved)?;
                if let Some(origin) = docking_origin {
                    shape.field_origins.docked_vehicle = origin;
                }
                if let Some(reduced) = &mut self.reduced_issues {
                    reduced.observe_attachment(unresolved, &values);
                }
                shape.item_guid = values.guid;
                shape.item_class_name = values.class_name;
            }
        }
        Ok(())
    }
}

fn read_shape(
    definition: Option<&PortDefinition>,
    xml: Option<&VehiclePortSelection<'_>>,
    name: SourcedValue<String>,
    proof: Option<&AuthoredEntryPath>,
    capture: &Capture<'_>,
    vehicle: &mut VehiclePortRead<'_>,
    raw_flags: bool,
) -> Result<LoadoutPort, CatalogError> {
    let attributes = match (definition, xml) {
        (Some(definition), _) => capture.definition_attributes(definition, proof, raw_flags)?,
        (None, Some(xml)) => capture.vehicle_attributes(xml, proof, vehicle, raw_flags)?,
        (None, None) => {
            return Ok(LoadoutPort {
                flags: capture.unobserved_port_flags(),
                raw_flags: raw_flags.then(|| Box::new(capture.unobserved_port_flags())),
                ..LoadoutPort::named(name)
            });
        }
    };
    let mut port = LoadoutPort {
        min_size: attributes.min_size,
        max_size: attributes.max_size,
        types: attributes.types,
        flags: attributes.flags,
        raw_flags: attributes.raw_flags.map(Box::new),
        port_tags: attributes.port_tags,
        required_tags: attributes.required_tags,
        display_name_key: attributes.display_name_key,
        ..LoadoutPort::named(name)
    };
    if let Some(visibility) = attributes.visibility {
        port.visibility = visibility;
    }
    Ok(port)
}
