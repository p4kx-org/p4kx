// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use p4kx_assembly::{LoadoutReferenceSelection, LoadoutTargetGuid, Target, Unresolved};
use p4kx_extraction::{DataForgeError, FieldOrigin, Record, SourceUseRef, SourceUseRole};

use crate::build::original_input;
use crate::{CatalogError, ExportAccountingError};

use super::{Capture, State};

#[derive(Default)]
pub(super) struct BodyFailureOrigins {
    missing_instances: HashSet<u32>,
    consumers: HashMap<LoadoutReferenceSelection, u32>,
}

impl State {
    pub(super) fn observe_attachment_body_failure(
        &mut self,
        record: &Record<'_>,
        error: &DataForgeError,
    ) {
        if matches!(
            error,
            DataForgeError::IndexOutOfRange { part: "Record", index, target: "instance", target_index }
                if *index == record.index() as usize && u16::try_from(*target_index).is_ok()
        ) {
            self.body_failures
                .get_or_insert_with(Box::default)
                .missing_instances
                .insert(record.index());
        }
    }
}

impl Capture<'_> {
    pub(super) fn retain_unreadable_record_reference(
        &self,
        selection: &LoadoutReferenceSelection,
        record: &Record<'_>,
    ) -> Result<(), CatalogError> {
        self.check_record(record)?;
        let mut state = self.lock()?;
        let State {
            body_failures,
            references,
            ..
        } = &mut *state;
        let index = record.index();
        let Some(failures) = body_failures
            .as_mut()
            .filter(|failures| failures.missing_instances.contains(&index))
        else {
            return Ok(());
        };
        let _ = references.get(selection, record.guid())?;
        let outcome = match failures.consumers.entry(selection.clone()) {
            Entry::Vacant(slot) => {
                slot.insert(index);
                Ok(())
            }
            Entry::Occupied(slot) if *slot.get() == index => Ok(()),
            Entry::Occupied(_) => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        };
        drop(state);
        outcome
    }

    pub(super) fn unreadable_body_outcome(
        &self,
        target: &Unresolved,
        guid: &LoadoutTargetGuid,
    ) -> Result<Option<(FieldOrigin, SourceUseRef)>, CatalogError> {
        let Some(selection) = target.reference_selection() else {
            return Ok(None);
        };
        if guid.selection() != Some(selection)
            || !matches!(target.target(), Target::Reference(raw) if *raw == guid.guid())
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let state = self.lock()?;
        let Some(index) = state
            .body_failures
            .as_ref()
            .and_then(|failures| failures.consumers.get(selection))
            .copied()
        else {
            return Ok(None);
        };
        let receipt = state.references.get(selection, guid.guid())?;
        drop(state);
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let original = receipt.retained_for(input)?;
        let (uses, _) = original.contributions();
        let attempted = input.origins().dataforge.at(
            original_input::record_body_location(index),
            SourceUseRole::Attempted,
        )?;
        Ok(Some((
            self.name_sources.origin(uses, false),
            attempted.reference().clone(),
        )))
    }
}
