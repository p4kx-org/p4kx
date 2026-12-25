// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::cryxml::{
    SourceAttributePosition, SourceDocument, SourceElement, SourceElementPosition, SourceReadError,
    SourceReadOptions,
};
use p4kx_extraction::{
    FieldOrigin, SourceLocation, SourceUse, SourceUseRole, SourceValue, SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::health_entry_metadata::EntryMetadata;
use super::{EntryCapture, EntryRead, EntryReceipt};
use crate::{CatalogError, ExportAccountingError};

#[path = "health_entry_source_xml_physics.rs"]
mod physics;

/// One original XML attribute and its spelling, namespace and value.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(transform = crate::schema_fields::every_field_required)]
pub struct SourceXmlAttribute {
    pub(crate) name: SourcedValue<String>,
    pub(crate) namespace: SourcedValue<Option<String>>,
    #[schemars(extend("x-gameText" = true))]
    pub(crate) value: SourcedValue<String>,
}

impl SourceXmlAttribute {
    /// Borrows the original attribute name.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<String> {
        &self.name
    }

    /// Borrows the original attribute namespace, when declared.
    #[must_use]
    pub const fn namespace(&self) -> &SourcedValue<Option<String>> {
        &self.namespace
    }

    /// Borrows the original attribute text.
    #[must_use]
    pub const fn value(&self) -> &SourcedValue<String> {
        &self.value
    }
}

/// One complete XML read and its actual Archive Entry evidence.
pub(crate) struct EntrySourceXml<'read> {
    document: SourceDocument<'read>,
    receipt: &'read EntryReceipt,
    entry: &'read EntryMetadata,
}

impl EntryReceipt {
    pub(crate) fn payload_read_result<T>(
        &self,
        value: SourceValue<T>,
        read_succeeded: bool,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let role = if read_succeeded {
            SourceUseRole::Conversion
        } else {
            SourceUseRole::Attempted
        };
        let entry = self.payload_entry()?;
        let source = (entry.collects_evidence() || !read_succeeded)
            .then(|| entry.payload_read(role))
            .transpose()?;
        Ok(self
            .source_uses()
            .value(value, source.as_slice(), read_succeeded))
    }
}

impl<'read> EntrySourceXml<'read> {
    pub(crate) fn parse(
        read: &'read EntryRead,
        capture: &EntryCapture<'_>,
    ) -> Result<Result<Self, SourceReadError>, CatalogError> {
        read.receipt().check_capture(capture)?;
        let document = match SourceDocument::parse(read.bytes(), SourceReadOptions::default()) {
            Ok(document) => document,
            Err(error) => return Ok(Err(error)),
        };
        Ok(Ok(Self {
            document,
            receipt: read.receipt(),
            entry: read.receipt().payload_entry()?,
        }))
    }

    pub(crate) fn identity(&self) -> Result<super::PhysicalEntryIdentity, CatalogError> {
        self.receipt
            .physical_payload_file(|name| name.replace('\\', "/"))
    }

    pub(crate) fn sources(&self) -> &p4kx_extraction::SourceUses {
        self.receipt.source_uses()
    }

    pub(crate) const fn format(&self) -> p4kx_extraction::cryxml::Format {
        self.document.format()
    }

    pub(crate) const fn is_lossy(&self) -> bool {
        self.document.is_lossy()
    }

    pub(crate) fn root(&self) -> SourceElement<'_> {
        self.document.root()
    }

    pub(crate) fn position(
        &self,
        node: SourceElement<'_>,
    ) -> Result<SourcedValue<SourceLocation>, CatalogError> {
        let location = self.node_location(node, "$node")?;
        let proof = self
            .entry
            .collects_evidence()
            .then(|| {
                self.entry
                    .payload_at(location.clone(), SourceUseRole::Selector)
            })
            .transpose()?;
        Ok(self.project(SourceValue::Present(location), proof.as_slice()))
    }

    pub(crate) fn name(
        &self,
        node: SourceElement<'_>,
    ) -> Result<SourcedValue<String>, CatalogError> {
        let proof = if self.entry.collects_evidence() {
            Some(
                self.entry
                    .payload_at(self.node_location(node, "$name")?, SourceUseRole::Payload)?,
            )
        } else {
            self.check_element(node)?;
            None
        };
        Ok(self.project(
            SourceValue::Present(node.name().to_owned()),
            proof.as_slice(),
        ))
    }

    pub(crate) fn attributes(
        &self,
        node: SourceElement<'_>,
    ) -> Result<Vec<SourceXmlAttribute>, CatalogError> {
        self.attributes_matching(node, |_| true)
    }

    pub(crate) fn attributes_matching(
        &self,
        node: SourceElement<'_>,
        include: impl Fn(&str) -> bool,
    ) -> Result<Vec<SourceXmlAttribute>, CatalogError> {
        self.check_element(node)?;
        node.attributes()
            .filter(|attribute| include(attribute.name()))
            .map(|attribute| {
                let (selector, value) = if self.entry.collects_evidence() {
                    let location = attribute_location(attribute.position(), attribute.name())?;
                    (
                        Some(
                            self.entry
                                .payload_at(location.clone(), SourceUseRole::Selector)?,
                        ),
                        Some(self.entry.payload_at(location, SourceUseRole::Payload)?),
                    )
                } else {
                    (None, None)
                };
                let name = self.project(
                    SourceValue::Present(attribute.name().to_owned()),
                    selector.as_slice(),
                );
                let namespace = name.map_ref(|_| attribute.namespace().map(str::to_owned));
                Ok(SourceXmlAttribute {
                    name,
                    namespace,
                    value: self.project(
                        SourceValue::Present(attribute.value().to_owned()),
                        value.as_slice(),
                    ),
                })
            })
            .collect()
    }

    pub(crate) fn invalid_declaration<'a, T>(
        &self,
        origins: impl Iterator<Item = &'a FieldOrigin>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let sources = self.sources();
        if !self.entry.collects_evidence() {
            sources.origin_with_origins(origins, false)?;
            return Ok(self.project(SourceValue::Invalid, &[]));
        }
        let origins = origins.collect::<Vec<_>>();
        Ok(sources.value_with_origins(SourceValue::Invalid, &origins)?)
    }

    pub(crate) fn evidence_location(
        &self,
        make: impl FnOnce() -> Option<SourceLocation>,
    ) -> Result<Option<SourceLocation>, CatalogError> {
        if !self.entry.collects_evidence() {
            return Ok(None);
        }
        Ok(Some(
            make().ok_or(ExportAccountingError::ConflictingSourceDatum)?,
        ))
    }

    pub(crate) fn retain<T>(
        &self,
        location: Option<SourceLocation>,
        value: T,
        role: SourceUseRole,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let source = if self.entry.collects_evidence() {
            let at = location.ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            Some(self.entry.payload_at(at, role)?)
        } else {
            None
        };
        Ok(self.project(SourceValue::Present(value), source.as_slice()))
    }

    fn project<T>(&self, value: SourceValue<T>, references: &[SourceUse]) -> SourcedValue<T> {
        self.receipt
            .source_uses()
            .value(value, references, !self.document.is_lossy())
    }

    fn check_element(&self, node: SourceElement<'_>) -> Result<(), CatalogError> {
        if !self.document.owns_element(node) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(())
    }

    fn node_location(
        &self,
        node: SourceElement<'_>,
        field: &str,
    ) -> Result<SourceLocation, CatalogError> {
        self.check_element(node)?;
        let (shape, coordinates) = match node.position() {
            SourceElementPosition::Text(range) => (
                "text",
                vec![coordinate(range.start)?, coordinate(range.end)?],
            ),
            SourceElementPosition::CryXml(node) => ("cryXml", vec![u64::from(node)]),
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        };
        Ok(location(shape, coordinates, field.to_owned()))
    }
}

fn attribute_location(
    position: &SourceAttributePosition,
    name: &str,
) -> Result<SourceLocation, CatalogError> {
    let (shape, coordinates) = match position {
        SourceAttributePosition::Text(range) => (
            "text",
            vec![coordinate(range.start)?, coordinate(range.end)?],
        ),
        SourceAttributePosition::CryXml {
            node_index,
            attribute_index,
        } => (
            "cryXml",
            vec![u64::from(*node_index), u64::from(*attribute_index)],
        ),
        _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
    };
    Ok(location(shape, coordinates, format!("@{name}")))
}

fn location(shape: &str, indices: Vec<u64>, field: String) -> SourceLocation {
    SourceLocation::Subresource {
        namespace: format!("xmlSource.{shape}"),
        indices,
        field,
    }
}
fn coordinate(value: usize) -> Result<u64, ExportAccountingError> {
    u64::try_from(value).map_err(|_| ExportAccountingError::CounterOverflow)
}

#[cfg(test)]
#[path = "health_entry_source_xml_tests.rs"]
mod tests;
