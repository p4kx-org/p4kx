// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_cryxml::{SourceAttributePosition, SourceElementPosition};

use super::{SourceLocation, Subresource};

const CRY_XML_NODE: &str = "cryxmlNode";
const CRY_XML_ATTRIBUTE: &str = "cryxmlAttribute";
const TEXT_XML_ELEMENT: &str = "textXmlElement";
const TEXT_XML_ATTRIBUTE: &str = "textXmlAttribute";

const PHYSICAL_FIELDS: &[(&str, char)] = &[
    ("$attributes", 'a'),
    ("$children", 'c'),
    ("$name", 'n'),
    ("$node", 'o'),
    ("name", 'i'),
    ("skipPart", 's'),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    CryXmlNode([u64; 1]),
    CryXmlAttribute([u64; 2]),
    TextElement([u64; 2]),
    TextAttribute([u64; 2]),
}

/// A physical XML coordinate with an exact short reference encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PhysicalXmlSite {
    position: Position,
    field: &'static str,
    field_tag: char,
}

impl PhysicalXmlSite {
    pub(crate) fn new(namespace: &str, indices: &[u64], field: &str) -> Option<Self> {
        let position = match (namespace, indices) {
            (CRY_XML_NODE, [node]) if u32::try_from(*node).is_ok() => Position::CryXmlNode([*node]),
            (CRY_XML_ATTRIBUTE, [node, attribute])
                if u32::try_from(*node).is_ok() && u32::try_from(*attribute).is_ok() =>
            {
                Position::CryXmlAttribute([*node, *attribute])
            }
            (TEXT_XML_ELEMENT, [start, end]) if start < end => {
                Position::TextElement([*start, *end])
            }
            (TEXT_XML_ATTRIBUTE, [start, end]) if start < end => {
                Position::TextAttribute([*start, *end])
            }
            _ => return None,
        };
        let (field, field_tag) = PHYSICAL_FIELDS
            .iter()
            .copied()
            .find(|&(name, _)| name == field)?;
        Some(Self {
            position,
            field,
            field_tag,
        })
    }

    #[must_use]
    pub(crate) const fn tags(&self) -> [char; 2] {
        let namespace = match self.position {
            Position::CryXmlNode(_) => 'n',
            Position::CryXmlAttribute(_) => 'a',
            Position::TextElement(_) => 'e',
            Position::TextAttribute(_) => 't',
        };
        [namespace, self.field_tag]
    }

    #[must_use]
    pub(super) const fn subresource(&self) -> Subresource<'_> {
        let (namespace, indices): (&str, &[u64]) = match &self.position {
            Position::CryXmlNode(indices) => (CRY_XML_NODE, indices),
            Position::CryXmlAttribute(indices) => (CRY_XML_ATTRIBUTE, indices),
            Position::TextElement(indices) => (TEXT_XML_ELEMENT, indices),
            Position::TextAttribute(indices) => (TEXT_XML_ATTRIBUTE, indices),
        };
        Subresource {
            namespace,
            indices,
            field: self.field,
        }
    }
}

impl SourceLocation {
    /// Addresses one original attribute by its text byte range or CryXml table coordinates.
    #[must_use]
    pub fn xml_attribute(position: &SourceAttributePosition, field: &str) -> Option<Self> {
        let (namespace, indices) = match position {
            SourceAttributePosition::Text(range) => (
                TEXT_XML_ATTRIBUTE,
                vec![range.start as u64, range.end as u64],
            ),
            SourceAttributePosition::CryXml {
                node_index,
                attribute_index,
            } => (
                CRY_XML_ATTRIBUTE,
                vec![u64::from(*node_index), u64::from(*attribute_index)],
            ),
            _ => return None,
        };
        Some(xml(namespace, indices, field))
    }

    /// Addresses one original element by its text byte range or CryXml node index.
    #[must_use]
    pub fn xml_element(position: &SourceElementPosition, field: &str) -> Option<Self> {
        let (namespace, indices) = match position {
            SourceElementPosition::Text(range) => {
                (TEXT_XML_ELEMENT, vec![range.start as u64, range.end as u64])
            }
            SourceElementPosition::CryXml(index) => (CRY_XML_NODE, vec![u64::from(*index)]),
            _ => return None,
        };
        Some(xml(namespace, indices, field))
    }
}

fn xml(namespace: &str, indices: Vec<u64>, field: &str) -> SourceLocation {
    SourceLocation::Subresource {
        namespace: namespace.to_owned(),
        indices,
        field: field.to_owned(),
    }
}
