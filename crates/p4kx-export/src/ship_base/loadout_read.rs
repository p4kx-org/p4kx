// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Attachment, EntityNode, LoadoutEntry, PortNode, PortSource};

use super::loadout_evidence::StandaloneLoadoutCapture;
use super::model::{LoadoutPort, Source, SourceKind};

const LOADOUT_FIELD: &str = "Components/SEntityComponentDefaultLoadoutParams/loadout";
const XML_LOADOUT_FIELD: &str = "Loadout/Items";
const PORT_FIELD: &str = "Components/SItemPortContainerComponentParams/Ports";

/// Controls materialization of the standalone `ShipBase` placements.
pub(crate) enum ShipLoadoutRead<'read, 'capture, 'source> {
    Base(Option<&'read mut StandaloneLoadoutCapture<'capture, 'source>>),
    Omit,
}

impl<'read, 'capture, 'source> ShipLoadoutRead<'read, 'capture, 'source> {
    pub(crate) fn for_catalog(
        capture: Option<&'read mut StandaloneLoadoutCapture<'capture, 'source>>,
    ) -> Self {
        capture.map_or(Self::Omit, |capture| Self::Base(Some(capture)))
    }

    pub(super) fn placements(self, entries: &[LoadoutEntry<'_>]) -> Vec<LoadoutPort> {
        match self {
            Self::Base(_) => loadout(entries),
            Self::Omit => Vec::new(),
        }
    }
}

pub(super) fn source(node: &EntityNode, record_path: &str) -> Source {
    node.loadout_file().map_or_else(
        || record_source(record_path, LOADOUT_FIELD),
        |path| Source {
            kind: SourceKind::LoadoutXml,
            file: path.to_owned(),
            field: XML_LOADOUT_FIELD.to_owned(),
        },
    )
}

fn record_source(file: &str, field: &str) -> Source {
    Source {
        kind: SourceKind::Record,
        file: file.to_owned(),
        field: field.to_owned(),
    }
}

fn supplier(port: &PortNode) -> Option<Source> {
    let origin = port.origin()?;
    Some(if origin.is_file() {
        Source {
            kind: SourceKind::LoadoutXml,
            file: origin.path().to_owned(),
            field: XML_LOADOUT_FIELD.to_owned(),
        }
    } else if port.source() == PortSource::PortDefault {
        record_source(origin.path(), PORT_FIELD)
    } else {
        record_source(origin.path(), LOADOUT_FIELD)
    })
}

fn loadout(entries: &[LoadoutEntry<'_>]) -> Vec<LoadoutPort> {
    entries
        .iter()
        .map(|entry| LoadoutPort {
            port: entry.path().to_owned(),
            class_name: entry.class_name().map(str::to_owned),
            guid: entry.guid(),
            supplied_by: supplier(entry.port()),
            origin: entry.port().source().code(),
            docked_vehicle: entry.entity().is_some_and(EntityNode::is_docked_vehicle),
            unresolved: match entry.port().attachment() {
                Attachment::Unresolved(unresolved) => Some(unresolved.error().to_string()),
                _ => None,
            },
        })
        .collect()
}
