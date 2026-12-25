// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use p4kx_assembly::{
    Attachment, LoadoutError, LoadoutReferenceSelection, LoadoutTargetGuid, Target, Unresolved,
};
use p4kx_extraction::{
    FieldOrigin, Record, SharedFieldOrigin, SourceLocation, SourceUse, SourceUseRef, SourceUseRole,
};

use super::Capture;
use super::attachment_values::AttachmentValues;
use crate::catalog_read::original::{OriginalErrorParameter, OriginalValuePart};
use crate::record_header_field::RecordHeaderField;
use crate::{CatalogError, ExportAccountingError};

#[derive(Default)]
pub(super) struct NonEntityReferences(HashMap<LoadoutReferenceSelection, SourceUse>);

pub(crate) struct LoadoutOutcomeEvidence {
    pub(crate) origin: FieldOrigin,
    pub(crate) read_attempt: Option<SourceUseRef>,
}

impl Capture<'_> {
    pub(super) fn retain_non_entity_reference(
        &self,
        selection: &LoadoutReferenceSelection,
        record: &Record<'_>,
        type_name: &str,
    ) -> Result<(), CatalogError> {
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let context = input.record_context(record)?;
        let Ok(original) = record.type_name() else {
            return Ok(());
        };
        if original != type_name {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let source =
            context.observe_header(RecordHeaderField::SourceType, SourceUseRole::Conversion)?;
        let mut state = self.lock()?;
        let _ = state.references.get(selection, record.guid())?;
        match state
            .non_entity_references
            .get_or_insert_with(Box::default)
            .0
            .entry(selection.clone())
        {
            Entry::Vacant(slot) => {
                slot.insert(source);
                Ok(())
            }
            Entry::Occupied(slot) if slot.get().reference() == source.reference() => Ok(()),
            Entry::Occupied(_) => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
    }

    pub(super) fn standalone_unresolved_origin(
        &self,
        attachment: &Attachment,
        values: &AttachmentValues,
        placement: &SharedFieldOrigin,
    ) -> Result<Option<LoadoutOutcomeEvidence>, CatalogError> {
        let mut read_attempt = None;
        let outcome = match attachment {
            Attachment::Entity(child) => {
                let selectors = self.target_selectors(child)?;
                if selectors.is_empty() {
                    return Ok(None);
                }
                self.name_sources.origin(&selectors, true)
            }
            Attachment::Unresolved(target) => match target.error() {
                LoadoutError::DanglingReference { guid } => {
                    let Some(outcome) = self.dangling_outcome(target, guid)? else {
                        return Ok(None);
                    };
                    outcome
                }
                LoadoutError::NotAnEntity { guid, .. } => {
                    let Some(outcome) = self.non_entity_outcome(target, guid)? else {
                        return Ok(None);
                    };
                    outcome
                }
                LoadoutError::UnreadableRecord { guid, .. } => {
                    let Some((outcome, attempt)) = self.unreadable_body_outcome(target, guid)?
                    else {
                        return Ok(None);
                    };
                    read_attempt = Some(attempt);
                    outcome
                }
                LoadoutError::UnknownClass { name } if target.class_selection().is_some() => {
                    if values.class_name.value() != Some(name) {
                        return Err(ExportAccountingError::ConflictingSourceDatum.into());
                    }
                    values.class_name.origin().clone()
                }
                _ => return Ok(None),
            },
            Attachment::Empty => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        };
        Ok(Some(LoadoutOutcomeEvidence {
            origin: self
                .name_sources
                .origin_with_shared_origins(placement, [&outcome], true)?,
            read_attempt,
        }))
    }

    fn non_entity_outcome(
        &self,
        target: &Unresolved,
        guid: &LoadoutTargetGuid,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let Some(selection) = target.reference_selection() else {
            return Ok(None);
        };
        if guid.selection() != Some(selection)
            || !matches!(target.target(), Target::Reference(raw) if *raw == guid.guid())
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let state = self.lock()?;
        let Some(header) = state
            .non_entity_references
            .as_ref()
            .and_then(|references| references.0.get(selection))
        else {
            return Ok(None);
        };
        let header = header.clone();
        let receipt = state.references.get(selection, guid.guid())?;
        drop(state);
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let original = receipt.retained_for(input)?;
        let (uses, complete) = original.contributions();
        let mut uses = uses.to_vec();
        uses.push(header);
        Ok(Some(self.name_sources.origin(&uses, complete)))
    }

    fn dangling_outcome(
        &self,
        target: &Unresolved,
        guid: &LoadoutTargetGuid,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let Some(selection) = target.reference_selection() else {
            return Ok(None);
        };
        if guid.selection() != Some(selection)
            || !matches!(target.target(), Target::Reference(raw) if *raw == guid.guid())
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let receipt = self.lock()?.references.get(selection, guid.guid())?;
        let original = receipt.retained_for(input)?;
        let (uses, complete) = original.contributions();
        let [operand] = uses else {
            return Ok(None);
        };
        if !is_dangling_operand(operand) {
            return Ok(None);
        }
        Ok(Some(self.name_sources.origin(uses, complete)))
    }
}

fn is_dangling_operand(used: &SourceUse) -> bool {
    let part = OriginalValuePart::Error(OriginalErrorParameter::Guid);
    used.role() == SourceUseRole::Payload
        && matches!(
            used.description().location(),
            SourceLocation::Subresource { namespace, indices, field }
                if namespace == OriginalValuePart::NAMESPACE
                    && matches!(indices.as_slice(), [_, _])
                    && field == part.label()
        )
}
