// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::build::original_input::OriginalCatalogInput;
use crate::export_ledger::ExportLedger;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, CatalogReadFailure, Kind};

/// A failed required Broker projection paired with its successfully emitted raw Flow owner.
pub(crate) struct BrokerProjectionFailure<'source> {
    pub(crate) ledger: ExportLedger,
    pub(crate) failure: CatalogReadFailure<'source>,
}

impl<'source> BrokerProjectionFailure<'source> {
    pub(crate) fn read(
        input: &OriginalCatalogInput<'_, '_>,
        admission: &RecordObservation<'_, 'source>,
        error: &(dyn std::error::Error + 'static),
    ) -> Result<Self, CatalogError> {
        let mut ledger = ExportLedger::default();
        if input.collects_evidence() {
            crate::template_derived_failures::observe(
                &mut ledger,
                admission,
                Kind::MissionBrokerEntries,
                error,
            )?;
        }
        Ok(Self {
            ledger,
            failure: CatalogReadFailure::of(admission.record(), error),
        })
    }
}
