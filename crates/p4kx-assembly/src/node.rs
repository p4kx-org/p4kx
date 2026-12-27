// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_dataforge::Record;

use crate::entities::describe;

#[cfg(test)]
#[path = "record_loadout_effect_tests.rs"]
mod record_loadout_effect_tests;
use crate::geometry_choice::GeometryChoice;
use crate::node_geometry::{self, PortFlags, Refinement};
use crate::node_inputs::NodeInputs;
use crate::node_notes;
use crate::resolver::LoadoutResolver;
use crate::resolver_observation::{self, LoadoutReadEvent};
use crate::spec::{EntitySpec, LoadoutSpec, TargetSpec};
use crate::tree::UnresolvedClass;
use crate::vehicle::flags_contain;
use crate::walk::Walk;
use crate::{
    Attachment, EntityNode, GeometryVariant, LoadoutError, LoadoutReferenceSelection,
    LoadoutTargetGuid, LoadoutXmlClassUse, PortConstraints, PortNode, PortVisibility, Target,
    Unresolved, VehicleImplementation,
};

#[path = "pending_ports.rs"]
mod pending_ports;
use pending_ports::{Pending, pending_ports};

/// The explicit Loadout and selected model of an attachment.
pub(crate) struct Overrides<'a> {
    loadout: &'a LoadoutSpec,
    variant: Option<&'a GeometryVariant>,
}

impl LoadoutResolver<'_> {
    /// Builds the node of an Entity whose own Loadout is overridden per port by `overrides`.
    pub(crate) fn node(
        &mut self,
        spec: &EntitySpec,
        overrides: Option<&Overrides<'_>>,
        walk: &mut Walk,
    ) -> EntityNode {
        let attached_vehicle = spec.docked_vehicle && !walk.is_root();
        if self.observation_stopped() {
            return shell(spec, attached_vehicle, false);
        }
        if self.stop_at_docked && attached_vehicle {
            walk.stopped_here();
            return shell(spec, attached_vehicle, false);
        }
        let mut issues = Vec::new();
        let mut ports = Vec::new();
        let retention = self.vehicle_retention(spec, walk.is_root());
        let loadout = overrides.map(|mount| mount.loadout);
        let Some(inputs) = self.node_inputs(spec, loadout, &mut issues, retention) else {
            return shell(spec, attached_vehicle, false);
        };
        let NodeInputs {
            vehicle,
            landing_gear,
            entries,
        } = inputs;
        let flags = PortFlags::new(spec, vehicle.as_deref());
        let record_observation = self
            .observation
            .as_ref()
            .filter(|observation| observation.observes_record_loadout_effects())
            .cloned();
        for pending in pending_ports(
            spec,
            &entries,
            vehicle.as_deref(),
            record_observation.as_deref(),
        ) {
            if walk.interrupt_if(self.stopped()) {
                break;
            }
            walk.enter(pending.name);
            let refinement = overrides.and_then(|mount| pending.refinement(spec, mount.variant?));
            let mut port = self.port_node(pending, walk, &mut issues, flags, refinement);
            walk.leave();
            port.visibility = visibility_of(&port, vehicle.as_deref());
            ports.push(port);
        }
        let (issues, notes) = node_notes::split(issues);
        EntityNode {
            ports,
            issues,
            notes,
            vehicle,
            landing_gear,
            ..shell(spec, attached_vehicle, true)
        }
    }

    fn port_node(
        &mut self,
        pending: Pending<'_>,
        walk: &mut Walk,
        issues: &mut Vec<LoadoutError>,
        flags: PortFlags<'_>,
        refinement: Option<Refinement<'_>>,
    ) -> PortNode {
        let constraints = pending
            .definition
            .as_deref()
            .and_then(PortConstraints::of_definition)
            .or_else(|| {
                flags
                    .vehicle
                    .and_then(|vehicle| vehicle.item_port(pending.name))
                    .and_then(PortConstraints::of_vehicle)
            })
            .map(Arc::new);
        let mut node = PortNode {
            name: pending.name.to_owned(),
            name_proof: pending.name_proof.cloned(),
            source: pending.source,
            definition: pending.definition,
            constraints,
            attachment: Attachment::Empty,
            nested: Vec::new(),
            visibility: PortVisibility::default(),
            origin: pending.origin.cloned(),
        };
        if !self.change(&mut node, walk, flags) {
            if !matches!(pending.target, TargetSpec::None) {
                node.attachment = self.attach(
                    pending.target,
                    pending.loadout,
                    pending.xml_use,
                    walk,
                    &flags.words(&node),
                    refinement,
                );
                self.resolve_javelin_station(flags.owner, &mut node, pending.loadout, walk);
            }
            if matches!(node.attachment, Attachment::Empty) {
                node.nested = self.nested_ports(pending.loadout, walk, issues);
            }
        }
        node
    }

    /// Resolves what one port holds.
    pub(crate) fn attach(
        &mut self,
        target: &TargetSpec,
        loadout: Option<&LoadoutSpec>,
        xml_use: Option<&LoadoutXmlClassUse>,
        walk: &mut Walk,
        words: &[&str],
        refinement: Option<Refinement<'_>>,
    ) -> Attachment {
        let failure = |named, error| unresolved(named, error, target, xml_use, None);
        if self.observation_stopped() {
            return failure(Target::Unreadable, LoadoutError::ObservationStopped);
        }
        let named = match target.named() {
            Ok(Some(named)) => named,
            Ok(None) => return Attachment::Empty,
            Err(error) => return failure(Target::Unreadable, error),
        };
        let Some(record) = self.record_of(target) else {
            return failure(named, missing_target_error(target));
        };
        let selected = match self.selected_target(target, &record) {
            Ok(selected) => selected,
            Err(error) => return failure(named, error),
        };
        let refinement = refinement.filter(|choice| choice.record_index == record.index());
        if let Some(error) = self.attachment_limit(walk, &selected, xml_use, refinement.is_some()) {
            let leaf_cycle = matches!(error, LoadoutError::Cycle { .. })
                && loadout.is_none_or(
                    |spec| matches!(spec, LoadoutSpec::Manual(entries) if entries.is_empty()),
                );
            return unresolved(
                named,
                error,
                target,
                xml_use,
                leaf_cycle.then_some(record.index()),
            );
        }
        let source = self.spec_record(&record);
        let spec = match source.as_ref() {
            Ok(spec) => spec,
            Err(error) => {
                let error = self.failed_attachment(&record, &selected, error, xml_use);
                return failure(named, error);
            }
        };
        let variant = refinement
            .map(|choice| choice.variant)
            .or_else(|| node_geometry::select_variant(&spec.variants, words));
        let overrides = loadout.map(|loadout| Overrides { loadout, variant });
        walk.ancestors.push(selected.guid());
        let mut child = self.node(spec, overrides.as_ref(), walk);
        walk.ancestors.pop();
        let selected = selected.with_xml_use(xml_use);
        child.attachment_target = Some(if self.retain_root_targets && walk.depth() == 1 {
            selected.with_value(named, child.class_name())
        } else {
            selected
        });
        if !self.observation_stopped() {
            if let Some(variant) = variant {
                node_geometry::apply_variant(&mut child, variant);
            }
            if let Some(ambiguity) = self.ambiguity(target) {
                child.issues.insert(0, ambiguity);
            }
        }
        Attachment::Entity(Box::new(child))
    }

    fn attachment_limit(
        &self,
        walk: &Walk,
        selected: &LoadoutTargetGuid,
        xml_use: Option<&LoadoutXmlClassUse>,
        refines_parent: bool,
    ) -> Option<LoadoutError> {
        let error = walk.limit(selected.guid(), refines_parent)?;
        if matches!(error, LoadoutError::TooDeep)
            && resolver_observation::notify(
                self.observation.as_deref(),
                LoadoutReadEvent::InventoryIncomplete,
            )
            .is_err()
        {
            return Some(LoadoutError::ObservationStopped);
        }
        Some(error.with_target(selected, xml_use))
    }

    fn failed_attachment(
        &self,
        record: &Record<'_>,
        selected: &LoadoutTargetGuid,
        error: &LoadoutError,
        xml_use: Option<&LoadoutXmlClassUse>,
    ) -> LoadoutError {
        if let (Some(observation), Some(selection)) =
            (self.observation.as_deref(), selected.selection())
        {
            let observed = match error {
                LoadoutError::NotAnEntity { type_name, .. } => {
                    observation.non_entity_reference(selection, record, type_name)
                }
                LoadoutError::UnreadableRecord { .. } => {
                    observation.unreadable_record_reference(selection, record)
                }
                _ => Ok(()),
            };
            if let Err(stopped) = observed {
                return stopped;
            }
        }
        error.clone().with_target(selected, xml_use)
    }

    fn selected_target(
        &self,
        target: &TargetSpec,
        record: &Record<'_>,
    ) -> Result<LoadoutTargetGuid, LoadoutError> {
        match target {
            TargetSpec::ClassName(class) => {
                if let (Some(observation), Some(selection)) =
                    (self.observation.as_deref(), class.selection())
                {
                    observation.class_record(selection, record)?;
                }
                Ok(LoadoutTargetGuid::from_class(record.guid(), class))
            }
            TargetSpec::Reference(reference) => Ok(LoadoutTargetGuid::from_reference(reference)),
            _ => Ok(LoadoutTargetGuid::unbound(record.guid())),
        }
    }

    /// Returns the ambiguity of a class name that several Entities have, if it is one.
    fn ambiguity(&self, target: &TargetSpec) -> Option<LoadoutError> {
        let TargetSpec::ClassName(name) = target else {
            return None;
        };
        let candidates = self.entities.class_candidates(name.value());
        (candidates.len() > 1).then(|| LoadoutError::AmbiguousClass {
            name: name.value().to_owned(),
            candidates: candidates.iter().map(describe).collect(),
        })
    }
}

/// Returns the visibility of `port`: the verdict of the vehicle implementation's part of that
/// name, else [`PortVisibility::Invisible`] when the port's own definition carries the flag
/// `invisible`.
fn visibility_of(port: &PortNode, vehicle: Option<&VehicleImplementation>) -> PortVisibility {
    let from_vehicle = vehicle.map_or(PortVisibility::Unspecified, |vehicle| {
        vehicle.port_visibility(&port.name)
    });
    if from_vehicle != PortVisibility::Unspecified {
        return from_vehicle;
    }
    let flagged = port
        .definition
        .as_deref()
        .is_some_and(|definition| flags_contain(definition.flags(), "invisible"));
    if flagged {
        PortVisibility::Invisible
    } else {
        PortVisibility::Unspecified
    }
}

/// Returns the node of `spec` without ports, issues, vehicle implementation and landing gear.
fn shell(spec: &EntitySpec, docked_vehicle: bool, expanded: bool) -> EntityNode {
    EntityNode {
        record_index: spec.record_index,
        classification: spec.classification.clone(),
        forge_origin: None,
        attachment_target: None,
        guid: spec.guid,
        record_path: spec.record_path.clone(),
        name: spec.name.clone(),
        ports: Vec::new(),
        issues: Vec::new(),
        notes: Vec::new(),
        geometry: spec.geometry.clone(),
        fallback: None,
        choice: GeometryChoice::Main,
        own_skin: None,
        paint_appearance: None,
        vehicle: None,
        landing_gear: Arc::from([]),
        landing_system_component: spec
            .vehicle
            .as_ref()
            .filter(|vehicle| vehicle.landing_system.is_some())
            .map(|vehicle| vehicle.component),
        docked_vehicle,
        loadout_file: match &spec.loadout {
            Some(LoadoutSpec::Xml(path)) => Some(Arc::clone(path.text())),
            _ => None,
        },
        expanded,

        size: spec.size,
        container: spec.container,
        object_containers: Arc::clone(&spec.object_containers),
        zones: Arc::clone(&spec.zones.chunks),
        animation_database: spec.animation_database.clone(),
        hidden_ports: Arc::clone(&spec.zones.hidden_ports),
    }
}

fn missing_target_error(target: &TargetSpec) -> LoadoutError {
    match target {
        TargetSpec::Reference(reference) => LoadoutError::DanglingReference {
            guid: LoadoutTargetGuid::from_reference(reference),
        },
        TargetSpec::ClassName(name) => LoadoutError::UnknownClass {
            name: name.value().to_owned(),
        },
        _ => LoadoutError::UnknownClass {
            name: String::new(),
        },
    }
}

fn unresolved(
    target: Target,
    error: LoadoutError,
    source: &TargetSpec,
    xml_use: Option<&LoadoutXmlClassUse>,
    leaf_cycle_record: Option<u32>,
) -> Attachment {
    let error = match source {
        TargetSpec::Reference(reference) => error.with_reference(reference),
        _ => error,
    };
    let reference: Option<LoadoutReferenceSelection> = source.reference_selection().cloned();
    let class = match source {
        TargetSpec::ClassName(name) => name.selection().map(|selection| {
            Box::new(UnresolvedClass {
                selection: selection.clone(),
                xml_use: xml_use.cloned(),
            })
        }),
        _ => None,
    };
    Attachment::Unresolved(Unresolved {
        target,
        error,
        leaf_cycle_record,
        reference,
        class,
    })
}
