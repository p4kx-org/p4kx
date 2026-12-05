// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub(crate) use p4kx_assembly::PaintPort;
use p4kx_assembly::{LoadoutError, VehicleImplementation, VehicleItemPort};
use p4kx_extraction::{FieldOrigin, SourcedValue};

#[path = "paint_record_ports.rs"]
pub(crate) mod record;

#[cfg(test)]
mod tests;

use crate::guid_text::CatalogGuid;

const PAINTS: &str = "Paints";

/// What the paints of a ship are derived from: the paint ports of its Record and of the vehicle
/// implementation the ship base data read.
#[derive(Debug)]
pub(crate) struct VehicleFacts {
    pub(crate) source_record_index: Option<u32>,
    pub(crate) ship: CatalogGuid,
    pub(crate) guid_origin: FieldOrigin,
    pub(crate) record: RecordPaintInputs,
    pub(crate) implementation: VehiclePorts,
}

/// Port and fallback tag facts from one physical Ship's DataForge Record.
#[derive(Debug, Default)]
pub(crate) struct RecordPaintInputs {
    pub(crate) ports: Vec<RecordPaintPort>,
    pub(crate) tags: Option<SourcedValue<Vec<String>>>,
}

#[derive(Debug)]
pub(crate) struct RecordPaintPort {
    pub(crate) ordinal: usize,
    pub(crate) value: PaintPort,
    pub(crate) origin: FieldOrigin,
}

/// One eligible port's coordinate before normalized signatures are deduplicated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PaintPortPosition {
    Record(usize),
    VehicleXml(usize),
}

/// The paint ports of a vehicle implementation and why it was not read in full, if it was not. A
/// file the Archive lacks is a fact of the game data, not an unread file.
#[derive(Debug, Clone, Default)]
pub(crate) struct VehiclePorts {
    pub(crate) ports: Vec<PaintPort>,
    pub(crate) unreadable: Option<String>,
    pub(crate) receipts: Vec<XmlPortReceipt>,
}

/// One effective XML port's position and original source evidence.
#[derive(Debug, Clone)]
pub(crate) struct XmlPortReceipt {
    pub(crate) ordinal: usize,
    pub(crate) origin: FieldOrigin,
}

pub(crate) struct SelectedPort<T> {
    pub(crate) matched: T,
    pub(crate) origin: FieldOrigin,
}

pub(crate) fn takes_paints(port: &VehicleItemPort) -> bool {
    port.types()
        .iter()
        .any(|kind| kind.eq_ignore_ascii_case(PAINTS))
}

pub(crate) fn value(port: &VehicleItemPort) -> PaintPort {
    PaintPort::new(Some(port.port_tags()), Some(port.required_tags()))
}

/// Returns whether `issue` only says that the Archive lacks a vehicle implementation file or a
/// patch file.
const fn is_missing_file(issue: &LoadoutError) -> bool {
    matches!(issue, LoadoutError::MissingVehicleImplementation { .. })
}

/// Returns the first of `issues` that is more than a file the Archive lacks.
fn first_unread(issues: &[LoadoutError]) -> Option<&LoadoutError> {
    issues.iter().find(|issue| !is_missing_file(issue))
}

impl VehiclePorts {
    /// Returns the paint ports of `vehicle`, the implementation read for a ship with the
    /// Modification applied: its item ports that take `Paints`, with the required tags the patch
    /// leaves them. `vehicle` is `None` when the ship names no implementation or it could not be
    /// read; `definition` is the file the ship names, if any, and `read_issues` are the issues of
    /// reading it, which tell a file the Archive lacks from one that cannot be read.
    pub(crate) fn of(
        vehicle: Option<&VehicleImplementation>,
        definition: Option<&str>,
        read_issues: &[LoadoutError],
    ) -> Self {
        let Some(implementation) = vehicle else {
            let own = || {
                read_issues.iter().filter(|issue| {
                    matches!(
                        issue,
                        LoadoutError::VehicleImplementation { .. }
                            | LoadoutError::MissingVehicleImplementation { .. }
                    )
                })
            };
            let lacks_file = own().next().is_some() && own().all(is_missing_file);
            return Self {
                ports: Vec::new(),
                unreadable: definition.filter(|_| !lacks_file).map(|path| {
                    own().next().map_or_else(
                        || format!("the vehicle implementation {path}: it cannot be read"),
                        ToString::to_string,
                    )
                }),
                receipts: Vec::new(),
            };
        };
        Self {
            ports: implementation
                .item_ports()
                .filter_map(|part| part.item_port())
                .filter(|port| takes_paints(port))
                .map(value)
                .collect(),
            unreadable: Self::unreadable(implementation),
            receipts: Vec::new(),
        }
    }

    pub(crate) fn unreadable(vehicle: &VehicleImplementation) -> Option<String> {
        first_unread(vehicle.issues()).map(ToString::to_string)
    }
}
