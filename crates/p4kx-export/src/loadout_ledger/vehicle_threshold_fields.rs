// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{VehicleThresholdKind, VehicleThresholdUse};
use p4kx_extraction::SourceUseRole;

use super::super::Capture;
use super::super::vehicle_stage::Contributions;
use super::vehicle_field_binding::Binding;
use crate::catalog_read::original::{EntryCapture, RecordSubjectKey};
use crate::ship_base::ThresholdFieldOrigins;
use crate::{CatalogError, ExportAccountingError};

impl Capture<'_> {
    pub(super) fn threshold_field(
        &self,
        record_index: u32,
        threshold: VehicleThresholdUse<'_>,
    ) -> Result<(), CatalogError> {
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let mut state = self.lock()?;
        let pending = state
            .vehicles
            .pending
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        if pending.subject.key().map(RecordSubjectKey::index) != Some(record_index)
            || !pending.totals_seen
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let binding = Binding {
            state: &state,
            pending,
            entries: &EntryCapture::for_input(input),
        };
        let fields = binding.threshold(threshold)?;
        state
            .vehicles
            .pending
            .as_mut()
            .ok_or(ExportAccountingError::UnobservedFailure)?
            .thresholds
            .get_or_insert_with(Box::default)
            .push(threshold.kind(), threshold.index(), fields)
    }
}

impl Binding<'_, '_> {
    fn threshold(
        &self,
        threshold: VehicleThresholdUse<'_>,
    ) -> Result<ThresholdFieldOrigins, CatalogError> {
        let health = threshold.attribute("damageMax");
        let ratio = match threshold.kind() {
            VehicleThresholdKind::Destruction => threshold.destruction_ratio(),
            VehicleThresholdKind::Detach => threshold.attribute("detachRatio"),
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        };
        let selected = self
            .pending
            .selected
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let uses_ratio = ratio.is_some() || threshold.kind() == VehicleThresholdKind::Detach;
        let mut selectors = Contributions::default();
        selectors.add(selected.caller.selection()?);
        self.attribute(health, SourceUseRole::Selector, &mut selectors)?;
        if uses_ratio {
            self.attribute(ratio, SourceUseRole::Selector, &mut selectors)?;
        }
        for site in threshold.behavior_selectors() {
            self.site(site, SourceUseRole::Selector, &mut selectors)?;
        }
        if !threshold.behavior_selectors_complete() {
            selectors.incomplete();
        }
        let uses = self.entries.source_uses();
        let documents = selected
            .threshold_documents
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let origin = selectors.origin_with_shared(uses, documents)?;
        let part = selectors.branch(|inputs| {
            self.attribute(threshold.attribute("name"), SourceUseRole::Payload, inputs)?;
            Ok::<_, CatalogError>(inputs.origin_with_shared(uses, documents)?)
        })?;
        self.attribute(health, SourceUseRole::Conversion, &mut selectors)?;
        let health = selectors.origin_with_shared(uses, documents)?;
        let damage = if uses_ratio {
            self.attribute(ratio, SourceUseRole::Conversion, &mut selectors)?;
            selectors.origin_with_shared(uses, documents)?
        } else {
            health.clone()
        };
        Ok(ThresholdFieldOrigins {
            part,
            health,
            damage,
            origin,
        })
    }
}
