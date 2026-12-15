// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourceLocation;

use crate::{PortDefinitionPosition, PortNode, PortSource, PortTransform};

/// One original port declaration used while placing an Assembly part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortPlacementField {
    /// The attachment type selected the placement.
    AttachmentType,
    /// The port name selected a model node.
    PortName,
    /// The authored helper name selected the anchor.
    Helper,
    /// The authored translation used by the port offset.
    Position,
    /// The authored rotation used by the port offset.
    Rotation,
    /// The authored helper selected the child's inverse offset.
    ItemOffsetHelper,
}

impl PortPlacementField {
    /// Returns the original field relative to the physical port definition.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AttachmentType => "AttachmentImplementation",
            Self::PortName => "Name",
            Self::Helper => "AttachmentImplementation.Helper.Helper.Name",
            Self::Position => "AttachmentImplementation.Helper.Helper.Offset.Position",
            Self::Rotation => "AttachmentImplementation.Helper.Helper.Offset.Rotation",
            Self::ItemOffsetHelper => "AttachmentImplementation.Helper.Helper.ItemOffsetHelperName",
        }
    }
}

/// Original authored inputs retained by an actual port placement.
#[derive(Debug, Clone)]
pub struct PortPlacementSource {
    port: PortDefinitionPosition,
    fields: [Option<PortPlacementField>; 5],
}

impl PortPlacementSource {
    /// Returns the original physical port declaration.
    #[must_use]
    pub const fn port(&self) -> PortDefinitionPosition {
        self.port
    }

    /// Returns the original fields whose values were used.
    pub fn fields(&self) -> impl Iterator<Item = PortPlacementField> + '_ {
        self.fields.iter().copied().flatten()
    }

    /// Iterates the exact DataForge coordinates of the fields used in placement.
    pub fn locations(&self) -> impl Iterator<Item = (PortPlacementField, SourceLocation)> + '_ {
        self.fields().map(|field| {
            let location = SourceLocation::DataForge {
                record_index: self.port.record_index(),
                field: format!(
                    "Components[{}].Ports[{}].{}",
                    self.port.component_ordinal(),
                    self.port.port_ordinal(),
                    field.name(),
                ),
            };
            (field, location)
        })
    }

    pub(crate) fn worn(
        port: PortDefinitionPosition,
        [position, rotation]: [bool; 2],
        offset_helper: bool,
    ) -> Self {
        Self {
            port,
            fields: [
                Some(PortPlacementField::Helper),
                position.then_some(PortPlacementField::Position),
                rotation.then_some(PortPlacementField::Rotation),
                offset_helper.then_some(PortPlacementField::ItemOffsetHelper),
                None,
            ],
        }
    }

    pub(crate) fn skin(port: &PortNode) -> Option<Self> {
        Some(Self {
            port: port.definition()?.position(),
            fields: [
                Some(PortPlacementField::AttachmentType),
                None,
                None,
                None,
                None,
            ],
        })
    }

    pub(crate) fn anchor(
        port: &PortNode,
        placement: &crate::Placement,
        transform: Option<&PortTransform>,
        offset_node: bool,
    ) -> Option<Self> {
        let source = port.definition()?.position();
        let docked = offset_node && transform.is_some_and(|t| t.offset_helper().is_empty());
        let helper = matches!(placement, crate::Placement::Helper(_))
            && transform.is_some_and(|transform| !transform.helper().is_empty());
        let port_name = (matches!(placement, crate::Placement::PortNode) || docked)
            && port.source() == PortSource::PortDefault;
        let [position, rotation] = transform.map_or([false; 2], PortTransform::offset_fields);
        let fields = [
            if docked {
                Some(PortPlacementField::AttachmentType)
            } else {
                helper.then_some(PortPlacementField::Helper)
            },
            port_name.then_some(PortPlacementField::PortName),
            position.then_some(PortPlacementField::Position),
            rotation.then_some(PortPlacementField::Rotation),
            (offset_node && !docked).then_some(PortPlacementField::ItemOffsetHelper),
        ];
        fields.iter().any(Option::is_some).then_some(Self {
            port: source,
            fields,
        })
    }
}
