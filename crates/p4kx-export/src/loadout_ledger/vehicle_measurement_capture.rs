// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{ValueOrigin, VehicleTotalMetric};
use p4kx_extraction::SourceUses;

use super::vehicle_stage::{Contributions, MetricContributions};
use crate::ship_base::{
    DiagnosticOrigins, MeasurementOrigins, MetricOrigins, ShareOrigins, SourceKind,
};
use crate::{CatalogError, ExportAccountingError};

#[derive(Default)]
pub(super) struct MeasurementCapture {
    mass: MetricCapture,
    hull: MetricCapture,
}

#[derive(Default)]
pub(super) struct MetricCapture {
    base: ShareCapture,
    patch: ShareCapture,
    modification: ShareCapture,
    unreadable: Vec<DiagnosticOrigins>,
    partial: Vec<DiagnosticOrigins>,
    cleaned: Contributions,
    cleaned_count: usize,
}

#[derive(Default)]
struct ShareCapture {
    count: usize,
    operands: Contributions,
    selectors: Contributions,
}

impl MeasurementCapture {
    pub(super) fn metric(
        &mut self,
        metric: VehicleTotalMetric,
    ) -> Result<&mut MetricCapture, CatalogError> {
        match metric {
            VehicleTotalMetric::Mass => Ok(&mut self.mass),
            VehicleTotalMetric::HullHealth => Ok(&mut self.hull),
            _ => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
    }

    pub(super) fn finish(self, uses: &SourceUses) -> MeasurementOrigins {
        MeasurementOrigins {
            mass: self.mass.finish(uses),
            hull: self.hull.finish(uses),
        }
    }
}

impl MetricCapture {
    pub(super) fn sum(&mut self, source: ValueOrigin, counted: bool, field: &MetricContributions) {
        let group = match source {
            ValueOrigin::Base => &mut self.base,
            ValueOrigin::Patch => &mut self.patch,
            ValueOrigin::Elem => &mut self.modification,
        };
        group.count = group.count.saturating_add(usize::from(counted));
        group.operands.extend_from(&field.value);
        group.selectors.extend_from(&field.choice);
    }

    pub(super) fn diagnostic(&mut self, row: DiagnosticOrigins) {
        if row.read.is_some() {
            self.partial.push(row);
        } else {
            self.unreadable.push(row);
        }
    }

    pub(super) fn cleaned(&mut self, operand: Contributions) {
        self.cleaned_count = self.cleaned_count.saturating_add(1);
        self.cleaned.extend(operand);
    }

    fn finish(self, uses: &SourceUses) -> MetricOrigins {
        let sources = [
            (SourceKind::VehicleXml, &self.base),
            (SourceKind::PatchXml, &self.patch),
            (SourceKind::Modification, &self.modification),
        ]
        .into_iter()
        .filter(|(_, group)| group.count != 0)
        .map(|(kind, group)| ShareOrigins {
            kind,
            count: group.count,
            descriptor: group.selectors.origin(uses),
            contribution: group.operands.origin(uses),
        })
        .collect();
        MetricOrigins {
            sources,
            unreadable: self.unreadable,
            partial: self.partial,
            cleaned: (self.cleaned_count != 0)
                .then(|| (self.cleaned_count, self.cleaned.origin(uses))),
        }
    }
}
