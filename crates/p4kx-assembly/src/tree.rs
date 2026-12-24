// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_dataforge::Guid;
use p4kx_extraction::DataForgeOrigin;

use crate::bespoke::OwnSkin;
use crate::entities::class_name_of;
use crate::geometry_choice::GeometryChoice;
use crate::spec::LoadoutOrigin;
use crate::{
    Geometry, Incompatibility, ItemFacts, LandingGear, LoadoutError, LoadoutTargetGuid,
    ObjectContainerRef, PortConstraints, PortDefinition, PortVisibility, VehicleImplementation,
    ZoneChunk,
};
use crate::{ItemClassification, LoadoutEntry};

#[path = "loadout_target.rs"]
mod loadout_target;

pub(crate) use self::loadout_target::UnresolvedClass;
pub use self::loadout_target::{Target, Unresolved};

/// One Entity in a Loadout tree: its Record and its ports with what they hold.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityNode {
    pub(crate) record_index: Option<u32>,
    pub(crate) guid: Guid,
    pub(crate) record_path: String,
    pub(crate) name: String,
    pub(crate) ports: Vec<PortNode>,
    pub(crate) issues: Vec<LoadoutError>,
    pub(crate) notes: Vec<LoadoutError>,
    pub(crate) geometry: Option<Geometry>,
    pub(crate) fallback: Option<Geometry>,
    pub(crate) choice: GeometryChoice,
    /// The own skin of a story character's head for this part, see
    /// `EntityNode::wear_own_head_skins`; drawn when the Archive holds it, else `geometry`.
    pub(crate) own_skin: Option<OwnSkin>,
    pub(crate) paint_appearance: Option<Box<crate::vehicle_paint::PaintAppearance>>,
    pub(crate) vehicle: Option<Arc<VehicleImplementation>>,
    pub(crate) landing_gear: Arc<[LandingGear]>,
    pub(crate) landing_system_component: Option<usize>,
    pub(crate) docked_vehicle: bool,
    pub(crate) loadout_file: Option<Arc<str>>,
    pub(crate) expanded: bool,
    pub(crate) classification: ItemClassification,
    pub(crate) forge_origin: Option<Arc<DataForgeOrigin>>,
    pub(crate) attachment_target: Option<LoadoutTargetGuid>,
    pub(crate) size: Option<u32>,
    pub(crate) container: Option<Guid>,
    pub(crate) object_containers: Arc<[ObjectContainerRef]>,
    pub(crate) zones: Arc<[ZoneChunk]>,
    pub(crate) animation_database: Option<crate::creature_animation::AnimationDatabase>,
    pub(crate) hidden_ports: Arc<[String]>,
}

impl EntityNode {
    /// Returns the names of the ports whose items are not drawn when the Entity is worn, from the
    /// `HiddenParts` of its Record: a hat hides the hair. The names are in lower case, as the
    /// reader of the Record lowers them; compare them ignoring case.
    #[must_use]
    pub fn hidden_ports(&self) -> &[String] {
        &self.hidden_ports
    }

    /// Returns what the Entity offers a port: its item type, sub-type and size.
    #[must_use]
    pub fn item_facts(&self) -> ItemFacts {
        ItemFacts {
            class_name: self.class_name().to_owned(),
            item_type: self.classification.item_type_text().to_owned(),
            sub_type: self.classification.subtype_text().to_owned(),
            size: self.size,
        }
    }

    /// Returns the item type of the Entity's `AttachDef.Type`, e.g. `CargoGrid`; empty when the
    /// Record has none.
    #[must_use]
    pub fn attach_type(&self) -> &str {
        self.classification.item_type_text()
    }

    /// Returns the authored item classification selected for this Entity.
    #[must_use]
    pub const fn classification(&self) -> &ItemClassification {
        &self.classification
    }

    /// Returns the GUID of the `InventoryContainer` Record the Entity's
    /// `SCItemInventoryContainerComponentParams` name in `containerParams`, if it names one.
    #[must_use]
    pub const fn inventory_container(&self) -> Option<Guid> {
        self.container
    }

    /// Returns the vehicle implementation the Entity's Record names, with the Modification it
    /// selects applied, or `None` when the Record names none, the files were not given or the
    /// Entity is a docked vehicle the resolver stopped at.
    #[must_use]
    pub fn vehicle(&self) -> Option<&VehicleImplementation> {
        self.vehicle.as_deref()
    }

    /// Returns the landing gears of the `VehicleLandingGearSystem` Record the Entity's vehicle
    /// component names.
    #[must_use]
    pub fn landing_gear(&self) -> &[LandingGear] {
        &self.landing_gear
    }

    /// Returns whether the Entity is a docked vehicle: attached to a port and its
    /// `AttachDef.Type` starts with `NOITEM_Vehicle`, e.g. a snub craft in a ship's hangar port.
    /// The root of the tree is never one.
    #[must_use]
    pub const fn is_docked_vehicle(&self) -> bool {
        self.docked_vehicle
    }

    /// Returns the path of the XML Loadout file the Entity's own Loadout names
    /// (`SItemPortLoadoutXMLParams.loadoutPath`), or `None` for a Loadout in the Record.
    #[must_use]
    pub fn loadout_file(&self) -> Option<&str> {
        self.loadout_file.as_deref()
    }

    /// Returns whether the Entity's ports are built; `false` for a docked vehicle the resolver
    /// stopped at, whose ports are left out.
    #[must_use]
    pub const fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// Returns the socpak containers the Entity's Record names: the vehicle's object containers
    /// with their bone and offset, then the item's own container.
    #[must_use]
    pub fn object_containers(&self) -> &[ObjectContainerRef] {
        &self.object_containers
    }

    /// Returns the geometry the Entity's Record names, or `None` when it names none.
    #[must_use]
    pub const fn geometry(&self) -> Option<&Geometry> {
        self.geometry.as_ref()
    }

    /// Returns the physical Entity Record index, when supplied by DataForge.
    #[must_use]
    pub const fn record_index(&self) -> Option<u32> {
        self.record_index
    }

    /// Returns the ordinal of the first attachable component selected in this Record.
    #[must_use]
    pub const fn attachable_component_ordinal(&self) -> Option<usize> {
        self.classification.component()
    }

    /// Returns the original selection of this Entity when attached through a port.
    #[must_use]
    pub const fn attachment_target(&self) -> Option<&LoadoutTargetGuid> {
        self.attachment_target.as_ref()
    }

    /// Returns the GUID of the Entity's Record.
    #[must_use]
    pub const fn guid(&self) -> Guid {
        self.guid
    }

    /// Returns the record path, without `.xml`.
    #[must_use]
    pub fn record_path(&self) -> &str {
        &self.record_path
    }

    /// Returns the Record name, e.g. `EntityClassDefinition.AEGS_Avenger_Titan`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the class name, the Record name after `EntityClassDefinition.`.
    #[must_use]
    pub fn class_name(&self) -> &str {
        class_name_of(&self.name).unwrap_or(&self.name)
    }

    /// Returns the ports: those the Loadouts name in Loadout order, then the defined ports no
    /// Loadout names in definition order.
    #[must_use]
    pub fn ports(&self) -> &[PortNode] {
        &self.ports
    }

    /// Returns why the Entity's own Loadout cannot be read in full, e.g. a missing XML Loadout.
    #[must_use]
    pub fn issues(&self) -> &[LoadoutError] {
        &self.issues
    }

    /// Returns what the Loadout of the Entity only notes: nothing was kept from being read, as in
    /// an undecided Requirement of a loadout assortment. One note per assortment.
    #[must_use]
    pub fn notes(&self) -> &[LoadoutError] {
        &self.notes
    }

    /// Returns ports depth first in sibling order, with their names joined by `/`.
    #[must_use]
    pub fn walk(&self) -> Vec<(String, &PortNode)> {
        let mut ports = Vec::new();
        self.visit_ports(|path, route| {
            if let Some(&port) = route.last() {
                ports.push((path.to_owned(), port));
            }
        });
        ports
    }

    /// Visits ports in depth-first order with their exact path and containing ports.
    pub fn visit_ports<'node>(&'node self, visit: impl FnMut(&str, &[&'node PortNode])) {
        crate::tree_walk::visit(&self.ports, visit);
    }

    /// Visits each port in depth-first order with its name path, route and sibling ordinals.
    ///
    /// # Errors
    /// Stops at the first visitor error and returns it.
    pub fn try_visit_indexed_ports<'node, E>(
        &'node self,
        visit: impl FnMut(&str, &[&'node PortNode], &[usize]) -> Result<(), E>,
    ) -> Result<(), E> {
        crate::tree_walk::try_visit_indexed(self.ports(), visit)
    }

    /// Returns the default Loadout as one entry per port holding something, an Entity or an
    /// attachment that cannot be resolved, with its path of port names joined by `/`, depth
    /// first in port order. Ports that hold nothing are left out; [`Self::walk`] lists them.
    #[must_use]
    pub fn loadout(&self) -> Vec<LoadoutEntry<'_>> {
        LoadoutEntry::collect(self.ports(), false)
    }

    /// Returns default Loadout entries with their physical nested port positions.
    #[must_use]
    pub fn loadout_with_port_positions(&self) -> Vec<LoadoutEntry<'_>> {
        LoadoutEntry::collect(self.ports(), true)
    }

    /// Returns every port in the tree that cannot be resolved, with its path of port names
    /// joined by `/`, depth first in port order.
    pub fn unresolved(&self) -> impl Iterator<Item = (String, &Unresolved)> {
        self.walk()
            .into_iter()
            .filter_map(|(path, port)| match &port.attachment {
                Attachment::Unresolved(unresolved) => Some((path, unresolved)),
                _ => None,
            })
    }
}

/// One port of an Entity in a Loadout tree.
#[derive(Debug, Clone, PartialEq)]
pub struct PortNode {
    pub(crate) name: String,
    pub(crate) name_proof: Option<crate::LoadoutPath>,
    pub(crate) source: PortSource,
    pub(crate) definition: Option<Arc<PortDefinition>>,
    pub(crate) constraints: Option<Arc<PortConstraints>>,
    pub(crate) attachment: Attachment,
    pub(crate) nested: Vec<Self>,
    pub(crate) visibility: PortVisibility,
    pub(crate) origin: Option<LoadoutOrigin>,
}

impl PortNode {
    /// Borrows the original selection of the published port name.
    #[must_use]
    pub const fn name_proof(&self) -> Option<&crate::LoadoutPath> {
        self.name_proof.as_ref()
    }

    /// Returns what supplied the port's attachment: the Record or XML Loadout file of the
    /// Loadout entry, or the Record of the port definition for a port default. `None` for a port
    /// no entry or default names, and for a port the changes excluded or replaced.
    #[must_use]
    pub const fn origin(&self) -> Option<&LoadoutOrigin> {
        self.origin.as_ref()
    }

    /// Returns what the port takes: the types and sizes of its definition in the Entity Record,
    /// else of the item port of the vehicle implementation. `None` when neither states any.
    #[must_use]
    pub fn constraints(&self) -> Option<&PortConstraints> {
        self.constraints.as_deref()
    }

    /// Checks that an Entity fits the port; a port without [`Self::constraints`] takes any.
    ///
    /// # Errors
    ///
    /// Returns what does not fit.
    pub fn accepts(&self, item: &ItemFacts) -> Result<(), Incompatibility> {
        self.constraints()
            .map_or(Ok(()), |constraints| constraints.check(item))
    }

    /// Returns whether the port is shown: what the vehicle implementation's part of that name
    /// says ([`PortVisibility::Invisible`] when it carries the flag `invisible`), else
    /// [`PortVisibility::Invisible`] when the port definition carries that flag, else
    /// [`PortVisibility::Unspecified`].
    #[must_use]
    pub const fn visibility(&self) -> PortVisibility {
        self.visibility
    }

    /// Returns the ports of the nested Loadout of an empty port: a Loadout entry that names no
    /// Entity but carries entries of its own, e.g. the gear below a character's `Body_ItemPort`.
    /// Their source is [`PortSource::Override`]; empty for every other port.
    #[must_use]
    pub fn nested(&self) -> &[Self] {
        &self.nested
    }

    /// Returns the port name, as the Loadout or the port definition spells it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns where the port's attachment comes from.
    #[must_use]
    pub const fn source(&self) -> PortSource {
        self.source
    }

    /// Returns the port's definition in the Entity Record, or `None` when the Record defines no
    /// port of this name, e.g. a ship port from its vehicle definition.
    #[must_use]
    pub fn definition(&self) -> Option<&PortDefinition> {
        self.definition.as_deref()
    }

    /// Returns what the port holds.
    #[must_use]
    pub const fn attachment(&self) -> &Attachment {
        &self.attachment
    }
}

/// Where the attachment of a port comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortSource {
    /// The Entity's own default Loadout.
    Loadout,
    /// The Loadout the entry attaching the Entity gives, which overrides the Entity's own.
    Override,
    /// The default item of the port definition, used when no Loadout names the port.
    PortDefault,
    /// Nothing names the port; it is defined but holds nothing.
    Unset,
    /// Only the Entity's vehicle implementation declares the port: no Loadout entry names it and
    /// the Record defines no port of that name. It holds nothing and can take an Entity through
    /// [`LoadoutChanges::replace`](crate::LoadoutChanges::replace).
    Empty,
    /// The port is left out by [`LoadoutChanges::exclude`](crate::LoadoutChanges::exclude); it
    /// holds nothing.
    Excluded,
    /// The port holds the Entity [`LoadoutChanges::replace`](crate::LoadoutChanges::replace)
    /// names, with that Entity's own Loadout.
    Replaced,
}

impl PortSource {
    /// Returns the stable code of the source, e.g. `override`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Loadout => "loadout",
            Self::Override => "override",
            Self::PortDefault => "port_default",
            Self::Unset => "unset",
            Self::Empty => "empty",
            Self::Excluded => "excluded",
            Self::Replaced => "replaced",
        }
    }
}

/// What a port holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Attachment {
    /// Nothing.
    Empty,
    /// An Entity with its own ports.
    Entity(Box<EntityNode>),
    /// An Entity that cannot be resolved, with the reason.
    Unresolved(Unresolved),
}
