// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{
    Attachment, LoadoutOrigin, LoadoutTargetGuid, LoadoutXmlClassUse, PortNode, PortSource,
};
use p4kx_extraction::{FieldOrigin, SharedFieldOrigin, SourceValue};

use super::Capture;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{AuthoredEntryPath, EntryCapture};
use crate::record_header_field::RecordHeaderField;
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct SupplierOrigins {
    pub(crate) file: FieldOrigin,
    pub(crate) declaration: FieldOrigin,
}

impl Capture<'_> {
    pub(super) fn standalone_supplier_origins(
        &self,
        port: &PortNode,
        placement: &SharedFieldOrigin,
    ) -> Result<Option<SupplierOrigins>, CatalogError> {
        let Some(supplier) = port.origin() else {
            return Ok(None);
        };
        if !matches!(
            port.source(),
            PortSource::Loadout | PortSource::Override | PortSource::PortDefault
        ) {
            return Ok(None);
        }
        let Some(leaf) = self.port_name_proof(port.name(), port.name_proof())? else {
            return Ok(None);
        };
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let origins = match supplier {
            LoadoutOrigin::Record(path) => {
                let file = Self::record_supplier(input, &leaf, path)?;
                SupplierOrigins {
                    file: self
                        .name_sources
                        .origin_with_shared_origins(placement, [&file], true)?,
                    declaration: self.name_sources.origin_with_shared(placement, &[], true)?,
                }
            }
            LoadoutOrigin::File(path) => {
                let Some(usage) = xml_usage(port) else {
                    return Ok(None);
                };
                self.xml_supplier(input, &leaf, usage, path, placement)?
            }
        };
        Ok(Some(origins))
    }

    fn record_supplier(
        input: &OriginalCatalogInput<'_, '_>,
        leaf: &AuthoredEntryPath,
        expected: &str,
    ) -> Result<FieldOrigin, CatalogError> {
        let owner = leaf.record_owner()?;
        let record = input
            .forge()
            .record(owner)
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let path = record.record_path().map_err(CatalogError::DataForge)?;
        if path != expected {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let path = input
            .record_context(&record)?
            .header_conversion(RecordHeaderField::FileName, SourceValue::Present(path))?;
        Ok(path.origin().clone())
    }

    fn xml_supplier(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        leaf: &AuthoredEntryPath,
        usage: &LoadoutXmlClassUse,
        expected: &str,
        placement: &SharedFieldOrigin,
    ) -> Result<SupplierOrigins, CatalogError> {
        let operation = leaf
            .xml_operation()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let state = self.lock()?;
        if !state.files.contains(operation) {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        let candidate = state.graph.selection(operation)?.candidate()?;
        let selection = state.graph.selected_xml_use(usage, operation)?;
        drop(state);
        if candidate.as_str() != expected {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }

        // A cache hit can select the same spelling through a different caller.
        let supplier = selection
            .paths()
            .last()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let spelling = if supplier.as_str() == expected {
            supplier
        } else {
            &candidate
        };
        let original = spelling.retain_in(&EntryCapture::for_input(input))?;
        let (inputs, complete) = original.contributions();
        let file = self.name_sources.origin(inputs, complete);
        let mut selectors = Vec::new();
        let mut complete = true;
        for path in selection.paths() {
            path.check_input(input)?;
            let (inputs, known) = path.selector_inputs()?;
            selectors.extend(inputs);
            complete &= known;
        }
        let document = self.name_sources.origin(&selectors, complete);
        let declaration =
            self.name_sources
                .origin_with_shared_origins(placement, [&document], true)?;
        let file =
            self.name_sources
                .origin_with_shared_origins(placement, [&file, &document], true)?;
        Ok(SupplierOrigins { file, declaration })
    }
}

fn xml_usage(port: &PortNode) -> Option<&LoadoutXmlClassUse> {
    match port.attachment() {
        Attachment::Entity(entity) => entity
            .attachment_target()
            .and_then(LoadoutTargetGuid::class_xml_use),
        Attachment::Unresolved(target) => target.class_selection().and_then(|(_, usage)| usage),
        Attachment::Empty => None,
    }
}
