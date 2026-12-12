// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::EntityNode;
use p4kx_extraction::FieldOrigin;

use super::Capture;
use super::attachment_values;
use crate::catalog_read::original::AuthoredEntryPath;
use crate::loadout::alignment::LoadoutAlignment;
use crate::{CatalogError, ExportAccountingError};

impl Capture<'_> {
    pub(crate) fn attached_docking_origin(
        &self,
        child: &EntityNode,
        alignment: &LoadoutAlignment,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        if !self.catalog_docking {
            return Ok(None);
        }
        let Some(record) = child.record_index() else {
            return Ok(None);
        };
        let (owner, target) = alignment
            .placement_attachment()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        if owner.target_record_index().value() != Some(&record) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let classification = self.cargo_type_origin(record)?;
        let selected = if child
            .attachment_target()
            .is_some_and(|target| target.selection().is_some())
        {
            let input = self
                .input
                .ok_or(ExportAccountingError::UnboundHealthSubject)?;
            attachment_values::reference_selectors(&input.origins().dataforge, &target.source_uses)?
        } else {
            attachment_values::class_selectors(&target.source_uses)
        };
        let selection = self
            .name_sources
            .origin(&selected, target.source_set_complete);
        self.name_sources
            .origin_with_origins([&classification, &selection], true)
            .map(Some)
            .map_err(Into::into)
    }

    pub(crate) fn empty_docking_origin(
        &self,
        name: Option<&AuthoredEntryPath>,
    ) -> Result<Option<FieldOrigin>, CatalogError> {
        let Some(name) = name.filter(|_| self.catalog_docking) else {
            return Ok(None);
        };
        let (selectors, _) = name.selector_inputs()?;
        // Port identity alone leaves attachment selection incomplete.
        Ok(Some(self.name_sources.origin(&selectors, false)))
    }
}
