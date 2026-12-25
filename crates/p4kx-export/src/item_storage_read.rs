// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{CancelToken, RecordTree, SourcedValue};
use serde::Serialize;

use super::{ItemPhysics, Observed, PHYSICS, item_attachment, read_components};
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::CatalogFields;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::catalog_v3::inventory_item_occupancy::{self, InventoryItemOccupancy};
use crate::catalog_v3::inventory_owner_storage::{self, InventoryOwnerStorage};
use crate::catalog_v3::item_component_owner::ComponentOwner;
use crate::catalog_v3::tag_catalog;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;

/// One physical item's storage inputs, retaining duplicate components in source order.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageItem<'source> {
    /// Physical Record identity, including its GUID and index.
    pub source: CanonicalRecordHeader<'source>,
    /// Direct entity Tag references, independent of attachment fit strings.
    pub tags: SourcedValue<Vec<SourcedValue<CatalogRecordReference>>>,
    /// Authored mass, occupancy and storage components.
    pub components: SourcedValue<Vec<StorageComponent<'source>>>,
}

/// A relevant component, retaining the original array ordinal.
#[derive(Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub enum StorageComponent<'source> {
    /// Physical mass in kilograms when defined.
    Physics {
        /// Original component slot.
        component_ordinal: SourcedValue<u32>,
        /// Concrete physics declaration.
        physics: SourcedValue<ItemPhysics>,
    },
    /// Attachment classification and physical or display dimensions.
    Occupancy {
        /// Original component slot.
        component_ordinal: SourcedValue<u32>,
        /// Authored attachment definition.
        attachment: SourcedValue<Box<StorageOccupancy<'source>>>,
    },
    /// Original storage selection, including the container link and component ordinal.
    Container {
        /// Storage configuration on the item.
        configuration: Box<InventoryOwnerStorage<'source>>,
    },
}

/// Item classification and its independently authored storage measurements.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageOccupancy<'source> {
    /// Original attachment type.
    pub item_type: SourcedValue<&'source str>,
    /// Original attachment subtype.
    pub item_subtype: SourcedValue<&'source str>,
    /// Original fit tags, separate from the entity Tag graph.
    pub fit_tags: SourcedValue<&'source str>,
    /// Item volume, world dimensions and separate UI overrides.
    pub occupancy: InventoryItemOccupancy<'source>,
}

impl<'source> StorageOccupancy<'source> {
    fn read(
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Box<Self>, CatalogError> {
        let definition = item_attachment::AttachmentDefinition::from_observed(source);
        Ok(Box::new(Self {
            item_type: definition.item_type(notes)?,
            item_subtype: source.borrowed_label("SubType", notes)?,
            fit_tags: definition.tags(notes)?,
            occupancy: InventoryItemOccupancy::read(source, notes)?,
        }))
    }
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<StorageItem<'source>>>, CatalogError> {
    let input = projection.original();
    let context = input.origins().record(tree.record_index());
    let scope = input.record_scope(admission.record(), tree)?;
    let original = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&original, input, admission)?;
    let fields = CatalogFields::observed(tree.root(), "", &context, &capture)?;
    let mut notes = Vec::new();
    let tags = tag_catalog::entity_references(&fields, &mut notes, cancel)?;
    let numbers = RefCell::default();
    let components = read_components(&original, |fact| {
        let source = Observed::new(&original, input, fact, &capture, &numbers);
        Ok(Some(match source.source_type()? {
            PHYSICS => StorageComponent::Physics {
                component_ordinal: source.array_ordinal()?,
                physics: ItemPhysics::from_component(source, &mut notes)?,
            },
            item_attachment::COMPONENT => StorageComponent::Occupancy {
                component_ordinal: source.array_ordinal()?,
                attachment: source.owned(
                    inventory_item_occupancy::ATTACHMENT,
                    &[inventory_item_occupancy::ITEM_DEFINITION],
                    &mut notes,
                    StorageOccupancy::read,
                )?,
            },
            inventory_owner_storage::ITEM_COMPONENT => StorageComponent::Container {
                configuration: Box::new(InventoryOwnerStorage::item(
                    ComponentOwner::read(tree, &context, &original, fact)?,
                    source,
                    &mut notes,
                )?),
            },
            _ => return Ok(None),
        }))
    })?;
    let complete = input.collects_evidence() && components.origin().source_set_complete();
    Ok(ScopedSourceRead::new(
        vec![StorageItem {
            source: CanonicalRecordHeader::read(tree, input.origins())?,
            tags,
            components,
        }],
        notes,
        complete,
    ))
}
