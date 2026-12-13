// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{
    PaintPortMatch, VehicleAttributeEvidence, VehicleImplementation, VehiclePortSelection,
};
use p4kx_extraction::{
    Archive, CancelToken, FieldOrigin, SharedFieldOrigin, SourceUseRole, SourceUses,
};

use super::super::vehicle_capture;
use super::{Capture, Contributions, FileCall, VehicleFiles, attribute_role};
use crate::catalog_read::original::{EntryCapture, RecordSubjectKey};
use crate::paint_port::{self, PaintPort, SelectedPort, VehiclePorts, XmlPortReceipt};
use crate::{CatalogError, ExportAccountingError};

pub(crate) enum PaintSurveyMode<'choose, 'tree> {
    Observed,
    Selected(&'choose mut dyn FnMut(&PaintPort) -> Option<PaintPortMatch<'tree>>),
    Coverage,
}

#[derive(Default)]
pub(crate) struct PaintVehicleRead<'tree> {
    pub(crate) ports: VehiclePorts,
    pub(crate) winner: Option<SelectedPort<PaintPortMatch<'tree>>>,
    pub(crate) origin: Option<FieldOrigin>,
}

impl Capture<'_> {
    /// Binds the scoped vehicle files, effective XML selectors and paint attributes.
    pub(crate) fn paint_vehicle_survey<'tree>(
        &self,
        record_index: u32,
        vehicle: &VehicleImplementation,
        archive: &Archive,
        mode: PaintSurveyMode<'_, 'tree>,
    ) -> Result<PaintVehicleRead<'tree>, CatalogError> {
        let state = self.lock()?;
        let files = VehicleFiles {
            entries: self.input.map(EntryCapture::for_input),
            state: &state,
            call: state.port_vehicles.call(record_index).map(FileCall::from),
        };
        let result = files.survey(
            vehicle,
            archive,
            mode,
            &self.name_sources,
            self.cancel.as_ref(),
        );
        drop(state);
        result
    }

    /// Reads the effective Paint ports using the original selected Ship resolution.
    pub(crate) fn ship_paint_ports(
        &self,
        record_index: u32,
        vehicle: &VehicleImplementation,
        archive: &Archive,
    ) -> Result<Option<VehiclePorts>, CatalogError> {
        if !self.vehicle_paint_ports {
            return Ok(None);
        }
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let state = self.lock()?;
        let pending = state
            .vehicles
            .pending
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        if pending.subject.key().map(RecordSubjectKey::index) != Some(record_index) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let selected = pending
            .selected
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let files = VehicleFiles {
            entries: Some(EntryCapture::for_input(input)),
            state: &state,
            call: Some(FileCall {
                caller: &selected.caller,
                modification_observed: vehicle_capture::known(&pending.operands.modification),
                files: &pending.files,
            }),
        };
        let ports =
            files.ship_paint_ports(vehicle, archive, &self.name_sources, self.cancel.as_ref());
        drop(state);
        ports.map(Some)
    }
}

impl VehicleFiles<'_> {
    fn survey<'tree>(
        &self,
        vehicle: &VehicleImplementation,
        archive: &Archive,
        mut mode: PaintSurveyMode<'_, 'tree>,
        sources: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<PaintVehicleRead<'tree>, CatalogError> {
        let (mut proof, patch_absent) = self.paint_file_evidence(vehicle, archive)?;
        let mut port_coverage = Contributions::default();
        let mut shared = None;
        let mut prefix = PortPrefix::default();
        let mut result = PaintVehicleRead {
            ports: VehiclePorts {
                unreadable: VehiclePorts::unreadable(vehicle),
                ..VehiclePorts::default()
            },
            ..PaintVehicleRead::default()
        };
        for selected in vehicle.item_ports_with_selection() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            if !paint_port::takes_paints(selected.port()) {
                continue;
            }
            self.retain_survey_port(&selected, patch_absent, &mut port_coverage)?;
            let mut receipt = || {
                self.port_receipt(
                    sources,
                    &selected,
                    patch_absent,
                    shared.get_or_insert_with(|| proof.shared(sources)),
                    &mut prefix,
                )
            };
            match &mut mode {
                PaintSurveyMode::Observed => {
                    let origin = receipt()?;
                    result.ports.ports.push(paint_port::value(selected.port()));
                    result.ports.receipts.push(XmlPortReceipt {
                        ordinal: selected.ordinal(),
                        origin,
                    });
                }
                PaintSurveyMode::Selected(choose) if result.winner.is_none() => {
                    if let Some(matched) = choose(&paint_port::value(selected.port())) {
                        result.winner = Some(SelectedPort {
                            matched,
                            origin: receipt()?,
                        });
                    }
                }
                PaintSurveyMode::Selected(_) | PaintSurveyMode::Coverage => {}
            }
        }
        proof.extend(port_coverage);
        result.origin = Some(proof.origin(sources));
        Ok(result)
    }

    fn retain_survey_port(
        &self,
        selection: &VehiclePortSelection<'_>,
        patch_absent: bool,
        proof: &mut Contributions,
    ) -> Result<(), CatalogError> {
        let port = selection.port();
        let Some(item_type) = port
            .item_types()
            .iter()
            .find(|kind| crate::paint::is_paint_type(kind.item_type()))
        else {
            proof.incomplete();
            return Ok(());
        };
        if !(selection.is_complete()
            || patch_absent && selection.missing_explicit_patch_is_only_gap())
        {
            proof.incomplete();
        }
        for site in selection.selectors().chain(item_type.selection_sites()) {
            self.retain(site, SourceUseRole::Selector, proof)?;
        }
        let (item_type, type_origin) = item_type.item_type_source();
        for (value, evidence) in [
            (Some(item_type), type_origin),
            port.port_tags_source(),
            port.required_tags_source(),
        ] {
            let Some(evidence) = evidence else {
                if value.is_some() {
                    proof.incomplete();
                }
                continue;
            };
            self.retain(evidence.original(), SourceUseRole::Conversion, proof)?;
            for site in evidence.selectors() {
                self.retain(site, SourceUseRole::Selector, proof)?;
            }
        }
        Ok(())
    }

    fn ship_paint_ports(
        &self,
        vehicle: &VehicleImplementation,
        archive: &Archive,
        sources: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<VehiclePorts, CatalogError> {
        let mut result = VehiclePorts {
            unreadable: VehiclePorts::unreadable(vehicle),
            ..VehiclePorts::default()
        };
        let mut selections = vehicle
            .item_ports_with_selection()
            .filter(|selection| paint_port::takes_paints(selection.port()));
        let Some(first) = selections.next() else {
            return Ok(result);
        };
        let (basis, patch_absent) = self.paint_file_evidence(vehicle, archive)?;
        let basis = basis.shared(sources);
        let mut prefix = PortPrefix::default();
        for selected in std::iter::once(first).chain(selections) {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            let origin =
                self.port_receipt(sources, &selected, patch_absent, &basis, &mut prefix)?;
            result.ports.push(paint_port::value(selected.port()));
            result.receipts.push(XmlPortReceipt {
                ordinal: selected.ordinal(),
                origin,
            });
        }
        Ok(result)
    }

    fn paint_file_evidence(
        &self,
        vehicle: &VehicleImplementation,
        archive: &Archive,
    ) -> Result<(Contributions, bool), CatalogError> {
        let mut basis = Contributions::default();
        let directory_complete = self.select_files(Some(archive), &mut basis)?;
        let patch_absent = self
            .missing_explicit_patch_path(vehicle, directory_complete)
            .is_some();
        self.paint_contents(&mut basis)?;
        Ok((basis, patch_absent))
    }

    fn port_receipt(
        &self,
        sources: &SourceUses,
        selected: &VehiclePortSelection<'_>,
        patch_absent: bool,
        basis: &SharedFieldOrigin,
        prefix: &mut PortPrefix,
    ) -> Result<FieldOrigin, CatalogError> {
        prefix.extend(self, selected)?;
        let mut proof = prefix.inputs.clone();
        self.retain_port_inputs(selected, patch_absent, &mut proof)?;
        let (uses, complete) = proof.into_parts();
        Ok(sources.origin_with_shared(basis, &uses, complete)?)
    }

    fn retain_port_inputs(
        &self,
        selected: &VehiclePortSelection<'_>,
        patch_absent: bool,
        proof: &mut Contributions,
    ) -> Result<(), CatalogError> {
        if !(selected.is_complete()
            || patch_absent && selected.missing_explicit_patch_is_only_gap())
        {
            proof.incomplete();
        }
        if let Some(position) = selected.position() {
            self.retain(position, SourceUseRole::Selector, proof)?;
        } else {
            proof.incomplete();
        }
        let port = selected.port();
        let mut paint_type_observed = false;
        for kind in port.item_types() {
            for site in kind.selection_sites() {
                self.retain(site, SourceUseRole::Selector, proof)?;
            }
            let (value, evidence) = kind.item_type_source();
            let winner = crate::paint::is_paint_type(value);
            let role = if winner {
                SourceUseRole::Conversion
            } else {
                SourceUseRole::Selector
            };
            self.retain_paint_attribute(evidence, role, proof)?;
            if winner {
                paint_type_observed = true;
                break;
            }
        }
        if !paint_type_observed {
            proof.incomplete();
        }
        for (_, evidence) in [port.port_tags_source(), port.required_tags_source()] {
            self.retain_paint_attribute(evidence, SourceUseRole::Conversion, proof)?;
        }
        Ok(())
    }

    fn retain_paint_attribute(
        &self,
        evidence: Option<&VehicleAttributeEvidence>,
        role: SourceUseRole,
        proof: &mut Contributions,
    ) -> Result<(), CatalogError> {
        let Some(evidence) = evidence else {
            proof.incomplete();
            return Ok(());
        };
        self.retain(evidence.original(), attribute_role(evidence, role), proof)?;
        for site in evidence.selectors() {
            self.retain(site, SourceUseRole::Selector, proof)?;
        }
        Ok(())
    }

    fn paint_contents(&self, proof: &mut Contributions) -> Result<(), CatalogError> {
        let (Some(entries), Some(call)) = (&self.entries, self.call) else {
            proof.incomplete();
            return Ok(());
        };
        if call.files.is_empty() {
            proof.incomplete();
        }
        for selection in call.files {
            if let Some(payload) = selection.projected_payload(entries, SourceUseRole::Selector)? {
                proof.add(payload);
            }
        }
        Ok(())
    }
}

/// Binds each selector in the increasing effective port traversal prefix once.
#[derive(Default)]
struct PortPrefix {
    count: usize,
    inputs: Contributions,
}

impl PortPrefix {
    fn extend(
        &mut self,
        files: &VehicleFiles<'_>,
        selected: &VehiclePortSelection<'_>,
    ) -> Result<(), CatalogError> {
        let count = selected.selector_count();
        if count < self.count {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        for index in self.count..count {
            let site = selected
                .selector(index)
                .ok_or(ExportAccountingError::UnobservedFailure)?;
            files.retain(site, SourceUseRole::Selector, &mut self.inputs)?;
        }
        self.count = count;
        Ok(())
    }
}
