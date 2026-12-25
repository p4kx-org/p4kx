// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical container binding and optional selectors for location companions.

use p4kx_extraction::{
    Archive, Entry, EvidenceMode, InputScope, SourceInput, SourceLocation, SourceUse, SourceUseRole,
};

use crate::catalog_read::original::{EntryCapture, EntryXml};
use crate::entry_source::EntrySource;
use crate::starmap_xml::Root;
use crate::{CatalogError, ExportAccountingError};

pub(super) struct Directory {
    pub(super) proof: Option<SourceUse>,
}

impl Directory {
    pub(super) fn bind(
        archive: &Archive,
        outer: &Entry,
        container: &Archive,
        capture: &EntryCapture<'_>,
        descriptor: &EntryXml<'_, '_, '_>,
    ) -> Result<Self, CatalogError> {
        let entry = archive
            .observed_entry(outer)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let binding = container
            .container_input_origin()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let original = EntrySource::outer(capture, archive, outer)?
            .receipt()
            .physical_reference(capture)?;
        let declaring = descriptor.containing_entry()?.physical_reference(capture)?;
        if !binding.binding().is_same_entry(&entry.binding())
            || original.value() != declaring.value()
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let sources = capture.source_uses();
        if sources.evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(Self { proof: None });
        }
        let scope = sources.observe(SourceInput::ArchiveView(entry), InputScope::Payload)?;
        let count = u64::try_from(container.entries().len())
            .map_err(|_| ExportAccountingError::CounterOverflow)?;
        let proof = scope.at(
            SourceLocation::Subresource {
                namespace: "containerDirectory".to_owned(),
                indices: vec![0, count],
                field: "paths".to_owned(),
            },
            SourceUseRole::Selector,
        )?;
        Ok(Self { proof: Some(proof) })
    }
}

pub(super) fn node(
    xml: &EntryXml<'_, '_, '_>,
    node: Root<'_>,
) -> Result<Option<SourceUse>, CatalogError> {
    let source = xml.node_source(node)?;
    (xml.capture().source_uses().evidence_mode() == EvidenceMode::Checked)
        .then(|| source.selected())
        .transpose()
}

pub(super) fn attribute(
    xml: &EntryXml<'_, '_, '_>,
    node: Root<'_>,
    field: &'static str,
    role: SourceUseRole,
) -> Result<Option<SourceUse>, CatalogError> {
    (xml.capture().source_uses().evidence_mode() == EvidenceMode::Checked)
        .then(|| xml.attribute_source(node, field)?.observe(role))
        .transpose()
}
