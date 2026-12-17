// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Binds effective vehicle tag lists to the original XML attributes and document choices.

use p4kx_assembly::{VehicleAttributeEvidence, VehicleImplementation};
use p4kx_extraction::{FieldOrigin, SourceUseRole, SourceUses, SourceValue, SourcedValue};

use super::State;
use super::port_attributes::tag_words;
use super::vehicle_capture::{bind_site, bind_sites};
use super::vehicle_stage::{Contributions, PendingVehicle};
use crate::CatalogError;
use crate::catalog_read::original::{EntryCapture, VehicleCaller};

#[derive(Debug)]
pub(crate) struct VehicleTags {
    pub(crate) item_port_tags: SourcedValue<Vec<String>>,
    pub(crate) required_item_tags: SourcedValue<Vec<String>>,
}

pub(super) struct CapturedTags {
    documents: FieldOrigin,
    ports: Attribute,
    required: Attribute,
}

struct Attribute {
    words: Option<Vec<String>>,
    origin: FieldOrigin,
}

pub(super) fn capture(
    state: &State,
    pending: &PendingVehicle,
    caller: &VehicleCaller,
    entries: &EntryCapture<'_>,
    implementation: &VehicleImplementation,
) -> Result<CapturedTags, CatalogError> {
    let uses = entries.source_uses();
    let mut documents = bind_sites(
        state,
        pending,
        caller,
        entries,
        implementation.threshold_document_selectors(),
    )?;
    if !implementation.threshold_document_selectors_complete() {
        documents.incomplete();
    }
    let attribute = |(raw, evidence): (Option<&str>, Option<&VehicleAttributeEvidence>)| {
        let mut proof = Contributions::default();
        if let Some(evidence) = evidence {
            let site = evidence.original();
            let role = if site.checked_absence() {
                SourceUseRole::Selector
            } else {
                SourceUseRole::Conversion
            };
            proof.add(bind_site(state, pending, caller, entries, site, role)?);
            proof.extend(bind_sites(
                state,
                pending,
                caller,
                entries,
                evidence.selectors().iter(),
            )?);
        } else {
            proof.incomplete();
        }
        Ok::<_, CatalogError>(Attribute {
            words: raw.map(tag_words),
            origin: proof.origin(uses),
        })
    };
    Ok(CapturedTags {
        documents: documents.origin(uses),
        ports: attribute(implementation.item_port_tags_source())?,
        required: attribute(implementation.required_item_tags_source())?,
    })
}

pub(super) fn bind(
    pending: &mut PendingVehicle,
    uses: &SourceUses,
    selection: &FieldOrigin,
) -> Result<VehicleTags, CatalogError> {
    let unreadable = pending.unavailable_inputs();
    let Some(vehicle) = &mut pending.selected else {
        let missing = || {
            let value = if unreadable {
                SourceValue::Unreadable
            } else {
                SourceValue::Absent
            };
            uses.value_with_origins(value, &[selection])
        };
        return Ok(VehicleTags {
            item_port_tags: missing()?,
            required_item_tags: missing()?,
        });
    };
    let tags = &mut vehicle.tags;
    let field = |attribute: &mut Attribute| {
        let value = if unreadable {
            SourceValue::Unreadable
        } else {
            attribute
                .words
                .take()
                .map_or(SourceValue::Absent, SourceValue::Present)
        };
        uses.value_with_origins(value, &[selection, &tags.documents, &attribute.origin])
    };
    Ok(VehicleTags {
        item_port_tags: field(&mut tags.ports)?,
        required_item_tags: field(&mut tags.required)?,
    })
}
