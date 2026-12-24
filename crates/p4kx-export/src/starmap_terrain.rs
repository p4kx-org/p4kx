// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Terrain radius from the descriptor targeted by one starmap Child.

use std::collections::HashMap;

use p4kx_extraction::{Archive, SourceUse, SourceUseRole, SourceValue};

use crate::catalog_read::original::{EntryXml, XmlAttributeSource};
use crate::starmap_index::Index;
use crate::starmap_parse::{Body, Child};
use crate::starmap_xml::{self, Node};
use crate::{CatalogError, ExportAccountingError};

const FIELD: &str = "planetRadius";

/// Declarations in the container's own exposed entities.
pub(crate) struct Terrain {
    declarations: Vec<XmlAttributeSource>,
    radius: SourceValue<f64>,
    complete: bool,
}

impl Terrain {
    pub(crate) fn read(xml: &EntryXml<'_, '_, '_>) -> Result<Self, CatalogError> {
        let mut declarations = Vec::new();
        let mut radius = SourceValue::Absent;
        for entity in xml
            .root()
            .children()
            .filter(|node| node.name().eq_ignore_ascii_case("ExposedEntities"))
            .flat_map(Node::children)
            .filter(|node| node.name().eq_ignore_ascii_case("Entity"))
        {
            if let Some(raw) = starmap_xml::attribute(entity, FIELD) {
                declarations.push(xml.attribute_source(entity, FIELD)?);
                radius = if declarations.len() == 1 {
                    parse_metres(raw)
                } else {
                    SourceValue::Invalid
                };
            }
        }
        Ok(Self {
            declarations,
            radius,
            complete: !xml.is_lossy(),
        })
    }
}

fn parse_metres(raw: &str) -> SourceValue<f64> {
    match raw.trim().parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => SourceValue::Present(value),
        _ => SourceValue::Invalid,
    }
}

/// Evidence local to this placement's target, independent of the enclosing frame.
#[derive(Debug, Clone)]
pub(crate) struct Radius {
    pub(crate) value: SourceValue<f64>,
    pub(crate) inputs: Vec<SourceUse>,
    pub(crate) complete: bool,
}

impl Radius {
    pub(crate) fn resolve(
        child: &Child,
        archive: &Archive,
        index: &Index<'_>,
        bodies: &HashMap<usize, Body>,
    ) -> Result<Option<Self>, CatalogError> {
        let Some(target) = &child.external else {
            return Ok(None);
        };
        let (mut inputs, known) = target.selector_inputs()?;
        let Some(Body::Parsed { file, .. }) = index
            .find(target.as_str())
            .and_then(|entry| bodies.get(&entry))
        else {
            let candidates = index.candidates(target.as_str());
            let missing = child.proves_external_absence(archive, target, candidates);
            return Ok(Some(Self {
                value: if missing {
                    SourceValue::Absent
                } else {
                    SourceValue::Unreadable
                },
                inputs,
                complete: known && missing,
            }));
        };
        inputs.push(file.descriptor_selector()?);
        let terrain = file
            .terrain
            .as_ref()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        for source in &terrain.declarations {
            inputs.push(source.observe(SourceUseRole::Conversion)?);
        }
        Ok(Some(Self {
            value: terrain.radius.clone(),
            inputs,
            complete: known && terrain.complete,
        }))
    }
}
