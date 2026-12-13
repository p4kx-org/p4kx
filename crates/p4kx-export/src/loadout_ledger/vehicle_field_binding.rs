// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{VehicleAttributeEvidence, VehicleXmlSite};
use p4kx_extraction::{FieldOrigin, SourceUseRole};

use super::super::State;
use super::super::vehicle_stage::{Contributions, PendingVehicle};
use super::add_site;
use crate::catalog_read::original::EntryCapture;
use crate::{CatalogError, ExportAccountingError};

pub(super) struct Binding<'read, 'input> {
    pub(super) state: &'read State,
    pub(super) pending: &'read PendingVehicle,
    pub(super) entries: &'read EntryCapture<'input>,
}

impl Binding<'_, '_> {
    pub(super) fn with_operand(
        &self,
        common: &FieldOrigin,
        operand: Option<&VehicleAttributeEvidence>,
        role: SourceUseRole,
    ) -> Result<FieldOrigin, CatalogError> {
        let mut fact = Contributions::default();
        self.attribute(operand, role, &mut fact)?;
        let uses = self.entries.source_uses();
        Ok(uses.origin_with_origins([common, &fact.origin(uses)], true)?)
    }

    pub(super) fn attribute(
        &self,
        evidence: Option<&VehicleAttributeEvidence>,
        role: SourceUseRole,
        target: &mut Contributions,
    ) -> Result<(), CatalogError> {
        let Some(evidence) = evidence else {
            target.incomplete();
            return Ok(());
        };
        let original = evidence.original();
        let role = if original.checked_absence() {
            SourceUseRole::Selector
        } else {
            role
        };
        self.site(original, role, target)?;
        for selector in evidence.selectors() {
            self.site(selector, SourceUseRole::Selector, target)?;
        }
        Ok(())
    }

    pub(super) fn site(
        &self,
        site: &VehicleXmlSite,
        role: SourceUseRole,
        target: &mut Contributions,
    ) -> Result<(), CatalogError> {
        if !self.state.files.contains(site.file()) {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        add_site(self.pending, self.entries, site, role, target)
    }
}
