// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical evidence for the containers mounted by a weapon's default loadout.

use std::collections::BTreeSet;

use p4kx_extraction::{EvidenceMode, SourcedValue};
use schemars::JsonSchema;
use schemars::Schema;
use serde::Serialize;

use super::WeaponMagazineSlots;
use crate::CatalogError;
use crate::ExportAccountingError;
use crate::catalog_v3::catalog_item_alignment::PhysicalPort;
use crate::contract_loadout::Loadout;
use crate::contract_loadout::LoadoutPort;
use crate::guid_text::CatalogGuid;
use crate::loadout::alignment::AttachmentIdentity;
use crate::schema_fields::every_field_required;

#[path = "weapon_attachment_containers.rs"]
mod containers;
pub(crate) use containers::Container;
pub(crate) use containers::DeclaredContainer;

#[path = "weapon_attachment_index.rs"]
mod index;
pub(crate) use index::AttachmentIndex;

pub(crate) type FullReport =
    Report<SourcedValue<String>, SourcedValue<CatalogGuid>, SourcedValue<u32>>;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "WeaponDefaultAttachments", transform = every_field_required)]
pub(crate) struct Report<Name, Guid, Index> {
    default_attachments: Vec<Mount<Name, Guid, Index>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    default_attachments_complete: Option<bool>,
    unplaced_attachments: Vec<Unplaced<Name, Guid>>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "WeaponDefaultAttachment", transform = every_field_required)]
struct Mount<Name, Guid, Index> {
    port: PhysicalPort,
    port_name: Name,
    attachment_guid: Guid,
    magazine_record_index: Index,
    ammo_record_index: Index,
    declared_container: DeclaredContainer,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "UnplacedWeaponAttachment", transform = every_field_required)]
struct Unplaced<Name, Guid> {
    port_name: Option<Name>,
    entity_class_name: Option<Name>,
    entity_class_reference: Option<Guid>,
    #[schemars(length(min = 1))]
    reasons: BTreeSet<UnplacedReason>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "UnplacedAttachmentReason", extend("x-p4kx-vocabularyClass" = "control"))]
pub(crate) enum UnplacedReason {
    UndeclaredPort,
    UnknownEntity,
    AmbiguousEntity,
    AmbiguousContainer,
    UnresolvedAmmo,
    OutsideScope,
    Unreadable,
}

pub(crate) fn require_report(schema: &mut Schema) {
    every_field_required(schema);
    schema.insert("allOf".to_owned(), serde_json::json!([coverage_rule()]));
}

pub(crate) fn coverage_rule() -> serde_json::Value {
    serde_json::json!({
        "if": {"required": ["defaultAttachmentsComplete"], "properties": {"defaultAttachmentsComplete": {"const": false}}},
        "then": {"properties": {"unplacedAttachments": {"minItems": 1}}},
        "else": {"properties": {"unplacedAttachments": {"maxItems": 0}}}
    })
}

impl FullReport {
    pub(crate) fn for_mode(mode: EvidenceMode) -> Self {
        Self {
            default_attachments_complete: (mode == EvidenceMode::Checked).then_some(true),
            ..Self::default()
        }
    }

    pub(crate) fn read(
        weapon: &WeaponMagazineSlots<'_>,
        row: &Loadout,
        mut resolve: impl FnMut(
            u32,
            &AttachmentIdentity,
        ) -> Result<Container<SourcedValue<u32>>, CatalogError>,
    ) -> Result<Self, CatalogError> {
        let mut report = Self::default();
        for port in row.ports() {
            report.collect(weapon, port, &mut resolve)?;
        }
        report.check_coverage(row.port_inventory_complete);
        Ok(report)
    }
}

fn port_reasons(port: &LoadoutPort) -> BTreeSet<UnplacedReason> {
    let mut reasons = BTreeSet::new();
    if port.source_constraints().port_definition().is_none() {
        reasons.insert(UnplacedReason::UndeclaredPort);
    }
    if port.ambiguous_item_target() {
        reasons.insert(UnplacedReason::AmbiguousEntity);
    } else if let Some(code) = port.unresolved() {
        reasons.insert(match code {
            "unknown_class" | "dangling_reference" | "not_an_entity" => {
                UnplacedReason::UnknownEntity
            }
            "ambiguous_class" => UnplacedReason::AmbiguousEntity,
            _ => UnplacedReason::Unreadable,
        });
    }
    reasons
}

impl<Name, Guid, Index> Default for Report<Name, Guid, Index> {
    fn default() -> Self {
        Self {
            default_attachments: Vec::new(),
            default_attachments_complete: Some(true),
            unplaced_attachments: Vec::new(),
        }
    }
}

impl<Name, Guid, Index> Report<Name, Guid, Index>
where
    Name: From<SourcedValue<String>>,
    Guid: From<SourcedValue<CatalogGuid>>,
    Index: From<SourcedValue<u32>>,
{
    pub(crate) fn collect<E: From<CatalogError>>(
        &mut self,
        slots: &WeaponMagazineSlots<'_>,
        port: &LoadoutPort,
        resolve: impl FnOnce(u32, &AttachmentIdentity) -> Result<Container<Index>, E>,
    ) -> Result<(), E> {
        let alignment = port.source_constraints();
        let identity = alignment.attachment();
        if identity.is_none()
            && port.unresolved().is_none()
            && port.item_guid().is_none()
            && port.authored_item_class().is_none()
            && port.authored_item_reference().is_none()
        {
            return Ok(());
        }
        let reasons = port_reasons(port);
        if !reasons.is_empty() {
            self.reject(Some(port), reasons);
            return Ok(());
        }
        let (Some(position), Some(identity)) = (alignment.physical_port()?, identity) else {
            self.reject(Some(port), BTreeSet::from([UnplacedReason::Unreadable]));
            return Ok(());
        };
        let (Some(&record), Some(target)) = (
            identity.target_record_index().value(),
            identity.target_guid().value(),
        ) else {
            self.reject(Some(port), BTreeSet::from([UnplacedReason::Unreadable]));
            return Ok(());
        };
        if slots.owner().record_index().value() != Some(&position.owner_record_index())
            || port.item_guid() != Some(target.get())
        {
            return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
        }
        match resolve(record, identity)? {
            Container::Absent => {}
            Container::Unplaced(reason) => self.reject(Some(port), BTreeSet::from([reason])),
            Container::Unique(ammo) => self.default_attachments.push(Mount {
                port: position,
                port_name: port.name().clone().into(),
                attachment_guid: identity.target_guid().clone().into(),
                magazine_record_index: identity.target_record_index().clone().into(),
                ammo_record_index: ammo,
                declared_container: DeclaredContainer::for_record(slots, record)?,
            }),
        }
        Ok(())
    }

    pub(crate) fn check_coverage(&mut self, complete: bool) {
        if !complete && self.unplaced_attachments.is_empty() {
            self.reject(None, BTreeSet::from([UnplacedReason::Unreadable]));
        }
    }

    fn reject(&mut self, port: Option<&LoadoutPort>, reasons: BTreeSet<UnplacedReason>) {
        if let Some(complete) = &mut self.default_attachments_complete {
            *complete = false;
        }
        self.unplaced_attachments.push(Unplaced {
            port_name: port.map(|entry| entry.name().clone().into()),
            entity_class_name: port.and_then(|entry| {
                let name = entry.authored_item_class()?;
                Some(
                    entry
                        .source_item_class_name()
                        .map_ref(|_| name.to_owned())
                        .into(),
                )
            }),
            entity_class_reference: port.and_then(|entry| {
                let guid = entry.authored_item_reference()?;
                Some(
                    entry
                        .source_item_guid()
                        .map_ref(|_| CatalogGuid(guid))
                        .into(),
                )
            }),
            reasons,
        });
    }
}
