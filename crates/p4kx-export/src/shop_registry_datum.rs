// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    EvidenceMode, SourceUse, SourceUseRole, SourceUses, SourceValue, SourcedValue,
};

use crate::CatalogError;
use crate::catalog_read::original::{EntryXml, XmlAttributeSource};
use crate::starmap_xml::{Node, attribute};

#[derive(Debug)]
pub(crate) struct RegistryAttribute {
    text: String,
    origin: RegistryAttributeOrigin,
}

impl RegistryAttribute {
    pub(crate) fn read<'node>(
        xml: &EntryXml<'_, '_, '_>,
        node: impl Node<'node>,
        name: &'static str,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            text: attribute(node, name).unwrap_or_default().to_owned(),
            origin: RegistryAttributeOrigin::read(xml, node, name)?,
        })
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn value<T>(
        &self,
        sources: &SourceUses,
        value: Option<T>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        self.origin.value(sources, value)
    }

    #[cfg(test)]
    pub(crate) const fn fixture(text: String) -> Self {
        Self {
            text,
            origin: RegistryAttributeOrigin::Fixture,
        }
    }
}

#[derive(Debug)]
pub(crate) enum RegistryAttributeOrigin {
    Original {
        attribute: XmlAttributeSource,
        complete: bool,
    },
    Node {
        index: u32,
        lossy: bool,
    },
    #[cfg(test)]
    Fixture,
}

impl RegistryAttributeOrigin {
    pub(crate) const fn matches_node(&self, index: u32) -> bool {
        matches!(self.node_index(), Some(node) if node == index)
    }

    #[cfg_attr(
        not(test),
        expect(
            clippy::unnecessary_wraps,
            reason = "only test fixtures lack a physical XML node"
        )
    )]
    pub(crate) const fn node_index(&self) -> Option<u32> {
        match self {
            Self::Original { attribute, .. } => Some(attribute.node_index()),
            Self::Node { index, .. } => Some(*index),
            #[cfg(test)]
            Self::Fixture => None,
        }
    }

    pub(crate) fn read<'node>(
        xml: &EntryXml<'_, '_, '_>,
        node: impl Node<'node>,
        name: &'static str,
    ) -> Result<Self, CatalogError> {
        if xml.capture().source_uses().evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(Self::Node {
                index: xml.node_source(node)?.index(),
                lossy: xml.is_lossy(),
            });
        }
        Ok(Self::Original {
            attribute: xml.attribute_source(node, name)?,
            complete: !xml.is_lossy(),
        })
    }

    pub(crate) fn value<T>(
        &self,
        sources: &SourceUses,
        value: Option<T>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let value = value.map_or(SourceValue::Absent, SourceValue::Present);
        if sources.evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(sources.value(value, &[], false));
        }
        let (usage, complete) = self.observe(SourceUseRole::Conversion)?;
        Ok(sources.value(value, usage.as_slice(), complete))
    }

    pub(crate) fn observe(
        &self,
        role: SourceUseRole,
    ) -> Result<(Option<SourceUse>, bool), CatalogError> {
        match self {
            Self::Original {
                attribute,
                complete,
            } => Ok((Some(attribute.observe(role)?), *complete)),
            Self::Node { lossy, .. } => Ok((None, !lossy)),
            #[cfg(test)]
            Self::Fixture => Ok((None, false)),
        }
    }
}
