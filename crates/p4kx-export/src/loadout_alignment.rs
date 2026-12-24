// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Attachment, PortDefinitionPosition, PortNode};
use p4kx_extraction::{SourceUse, SourceUses, SourceValue, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::ledger::Capture;
use crate::CatalogError;
use crate::catalog_read::original::OriginalDatum;
use crate::catalog_v3::catalog_item_alignment::{
    AlignmentIndex, AttachmentDefinitionLink, PhysicalPort, PortDefinitionLink,
};
use crate::guid_text::CatalogGuid;
use crate::schema_fields::every_field_required;

#[path = "loadout_alignment_direct.rs"]
pub(crate) mod direct;

/// Resolves the canonical links used by a Loadout port.
pub(crate) trait AlignmentLookup {
    fn port(
        &mut self,
        position: PortDefinitionPosition,
    ) -> Result<PortDefinitionLink, CatalogError>;

    fn attachment(
        &mut self,
        record: u32,
        component: Option<usize>,
    ) -> Result<AttachmentDefinitionLink, CatalogError>;

    fn finish_owner(&mut self) -> Result<(), CatalogError> {
        Ok(())
    }
}

impl AlignmentLookup for AlignmentIndex<'_> {
    fn port(
        &mut self,
        position: PortDefinitionPosition,
    ) -> Result<PortDefinitionLink, CatalogError> {
        AlignmentIndex::port(self, position)
    }

    fn attachment(
        &mut self,
        record: u32,
        component: Option<usize>,
    ) -> Result<AttachmentDefinitionLink, CatalogError> {
        AlignmentIndex::attachment(self, record, component)
    }
}

#[derive(Debug, Default, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
/// The physical source links used by the resolved port.
pub struct LoadoutAlignment {
    port_definition: Option<PortDefinitionLink>,
    attached_item: Option<AttachedItem>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
struct AttachedItem {
    #[serde(flatten)]
    identity: AttachmentIdentity,
    definition: AttachmentDefinitionLink,
    #[serde(skip)]
    proof: Option<AttachmentProof>,
}

/// The exact attached Record selected by the resolved Loadout.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct AttachmentIdentity {
    pub(crate) target_guid: SourcedValue<CatalogGuid>,
    pub(crate) target_record_index: SourcedValue<u32>,
}

#[derive(Debug)]
pub(crate) struct AttachmentProof {
    pub(crate) source_uses: Vec<SourceUse>,
    pub(crate) source_set_complete: bool,
}

/// The bound identity, proof and selected target of one attached Record.
pub(crate) struct CapturedAttachment {
    pub(crate) identity: AttachmentIdentity,
    pub(crate) proof: AttachmentProof,
    pub(crate) target: Option<OriginalDatum<CatalogGuid>>,
}

/// The port constraints and the target reused by the port value projection.
pub(crate) struct CapturedAlignment {
    pub(crate) alignment: LoadoutAlignment,
    pub(crate) target: Option<OriginalDatum<CatalogGuid>>,
}

impl AttachmentIdentity {
    /// Borrows the GUID of the actually resolved attached Entity.
    #[must_use]
    pub const fn target_guid(&self) -> &SourcedValue<CatalogGuid> {
        &self.target_guid
    }

    /// Borrows the exact physical attached Record position.
    #[must_use]
    pub const fn target_record_index(&self) -> &SourcedValue<u32> {
        &self.target_record_index
    }
}

impl LoadoutAlignment {
    /// Borrows the source link for the resolved port definition.
    #[must_use]
    pub const fn port_definition(&self) -> Option<&PortDefinitionLink> {
        self.port_definition.as_ref()
    }

    /// Borrows the configuration link for the actually attached Entity.
    #[must_use]
    pub fn attachment_definition(&self) -> Option<&AttachmentDefinitionLink> {
        self.attached_item.as_ref().map(|item| &item.definition)
    }
    pub(crate) fn physical_port(&self) -> Result<Option<PhysicalPort>, CatalogError> {
        self.port_definition
            .as_ref()
            .map_or(Ok(None), PortDefinitionLink::physical_port)
    }

    pub(crate) fn attachment_component(&self) -> Result<Option<(u32, u32)>, CatalogError> {
        self.attached_item
            .as_ref()
            .map_or(Ok(None), |item| item.definition.physical_key())
    }

    pub(crate) fn attachment_proof(&self) -> Option<&AttachmentProof> {
        self.attached_item
            .as_ref()
            .and_then(|attachment| attachment.proof.as_ref())
    }

    pub(crate) fn release_projection_proof(&mut self) {
        if let Some(attachment) = &mut self.attached_item {
            attachment.proof = None;
        }
    }

    pub(crate) fn placement_attachment(&self) -> Option<(&AttachmentIdentity, &AttachmentProof)> {
        let attachment = self.attached_item.as_ref()?;
        Some((&attachment.identity, attachment.proof.as_ref()?))
    }

    /// Borrows the sourced identity of the actually attached Entity.
    #[must_use]
    pub fn attachment(&self) -> Option<&AttachmentIdentity> {
        self.attached_item
            .as_ref()
            .map(|attachment| &attachment.identity)
    }

    pub(crate) fn read(
        port: &PortNode,
        index: &mut dyn AlignmentLookup,
        mode: AlignmentMode<'_, '_>,
    ) -> Result<CapturedAlignment, CatalogError> {
        let port_definition = port
            .definition()
            .map(|definition| index.port(definition.position()))
            .transpose()?;
        let (attached_item, target) = match port.attachment() {
            Attachment::Entity(child) => match child.record_index() {
                Some(record) => {
                    let (identity, proof, target) = match mode {
                        AlignmentMode::Checked(capture) => {
                            let captured = capture.capture_attachment(
                                child.guid(),
                                record,
                                child.attachment_target(),
                            )?;
                            (captured.identity, Some(captured.proof), captured.target)
                        }
                        AlignmentMode::Values(sources) => {
                            let identity = AttachmentIdentity {
                                target_guid: sources.value(
                                    SourceValue::Present(CatalogGuid(child.guid())),
                                    &[],
                                    false,
                                ),
                                target_record_index: sources.value(
                                    SourceValue::Present(record),
                                    &[],
                                    false,
                                ),
                            };
                            (identity, None, None)
                        }
                    };
                    let item = AttachedItem {
                        identity,
                        proof,
                        definition: index
                            .attachment(record, child.attachable_component_ordinal())?,
                    };
                    (Some(item), target)
                }
                None => match mode {
                    AlignmentMode::Checked(capture) => (None, capture.attached_target(child)?),
                    AlignmentMode::Values(_) => (None, None),
                },
            },
            Attachment::Empty | Attachment::Unresolved(_) => (None, None),
        };
        Ok(CapturedAlignment {
            alignment: Self {
                port_definition,
                attached_item,
            },
            target,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum AlignmentMode<'read, 'input> {
    Checked(&'read Capture<'input>),
    Values(&'read SourceUses),
}
