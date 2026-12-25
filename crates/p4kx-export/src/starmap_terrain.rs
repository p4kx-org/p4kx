// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Terrain radius from the descriptor targeted by one starmap Child.

use std::collections::HashMap;
use std::sync::Arc;

use p4kx_extraction::{Archive, EvidenceMode, SourceUse, SourceUseRole, SourceValue};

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
    pub(crate) fn read(
        xml: &EntryXml<'_, '_, '_>,
        mode: EvidenceMode,
    ) -> Result<Self, CatalogError> {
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
                if mode == EvidenceMode::Checked {
                    declarations.push(xml.attribute_source(entity, FIELD)?);
                }
                radius = if matches!(radius, SourceValue::Absent) {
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

pub(crate) struct Radius {
    pub(crate) value: SourceValue<f64>,
    pub(crate) proof: Option<Arc<RadiusProof>>,
}

/// Evidence local to the target descriptor, independent of the enclosing frame.
#[derive(Debug)]
pub(crate) struct RadiusProof {
    pub(crate) inputs: Vec<SourceUse>,
    pub(crate) complete: bool,
}

impl Radius {
    pub(crate) const ABSENT: Self = Self {
        value: SourceValue::Absent,
        proof: None,
    };

    pub(crate) fn resolve(
        child: &Child,
        archive: &Archive,
        index: &Index<'_>,
        bodies: &HashMap<usize, Body>,
        mode: EvidenceMode,
    ) -> Result<Self, CatalogError> {
        let Some(target) = &child.external else {
            return Ok(Self::ABSENT);
        };
        let checked = mode == EvidenceMode::Checked;
        let (mut inputs, known) = if checked {
            target.selector_inputs()?
        } else {
            (Vec::new(), false)
        };
        let Some(Body::Parsed { file, .. }) = index
            .find(target.as_str())
            .and_then(|entry| bodies.get(&entry))
        else {
            let candidates = index.candidates(target.as_str());
            let missing = child.proves_external_absence(archive, target, candidates);
            return Ok(Self {
                value: if missing {
                    SourceValue::Absent
                } else {
                    SourceValue::Unreadable
                },
                proof: checked.then(|| {
                    Arc::new(RadiusProof {
                        inputs,
                        complete: known && missing,
                    })
                }),
            });
        };
        let terrain = file
            .terrain
            .as_ref()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let proof = if checked {
            inputs.push(file.descriptor_selector()?);
            for source in &terrain.declarations {
                inputs.push(source.observe(SourceUseRole::Conversion)?);
            }
            Some(Arc::new(RadiusProof {
                inputs,
                complete: known && terrain.complete,
            }))
        } else {
            None
        };
        Ok(Self {
            value: terrain.radius.clone(),
            proof,
        })
    }
}
