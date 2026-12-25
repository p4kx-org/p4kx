// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, EvidenceMode, SourceUseRole, SourceValue, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::check_cancel;
use crate::catalog_read::original::{EntryXml, SourcedXmlAttribute, XmlNodeSource};
use crate::schema_fields::every_field_required;
use crate::starmap_xml::{Node, Root, attribute};
use crate::{CatalogError, ExportAccountingError};

const PARTICLES: &str = "Particles";
const PARAMS: &str = "Params";
const RAIN_OCCLUSION: &str = "RainOcclusion";

/// One original particle-library element and its source-bound values.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ParticleLibraryElement {
    pub(super) node_index: SourcedValue<u32>,
    pub(super) parent_node_index: SourcedValue<u32>,
    pub(super) name: SourcedValue<String>,
    pub(super) attributes: Vec<SourcedXmlAttribute>,
    #[schemars(extend("x-gameText" = true))]
    pub(super) text: Vec<SourcedValue<String>>,
    pub(super) rain_occlusion: Option<SourcedValue<bool>>,
}

impl ParticleLibraryElement {
    /// Borrows the original element index.
    #[must_use]
    pub const fn node_index(&self) -> &SourcedValue<u32> {
        &self.node_index
    }

    /// Borrows the original parent index, absent at the root.
    #[must_use]
    pub const fn parent_node_index(&self) -> &SourcedValue<u32> {
        &self.parent_node_index
    }

    /// Borrows the original element name.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<String> {
        &self.name
    }

    /// Borrows the original attributes in source order.
    #[must_use]
    pub fn attributes(&self) -> &[SourcedXmlAttribute] {
        &self.attributes
    }

    /// Borrows the direct text occurrences in source order.
    #[must_use]
    pub fn text(&self) -> &[SourcedValue<String>] {
        &self.text
    }

    /// Borrows the typed rain occlusion cell for an applicable Params element.
    #[must_use]
    pub const fn rain_occlusion(&self) -> Option<&SourcedValue<bool>> {
        self.rain_occlusion.as_ref()
    }
}

struct Parent {
    source: XmlNodeSource,
    is_particles: bool,
}

pub(super) fn read(
    xml: &EntryXml<'_, '_, '_>,
    cancel: Option<&CancelToken>,
) -> Result<Vec<ParticleLibraryElement>, CatalogError> {
    let mut pending = vec![(xml.root(), None::<Parent>)];
    let mut elements = Vec::new();
    while let Some((node, parent)) = pending.pop() {
        check_cancel(cancel)?;
        let source = xml.node_source(node)?;
        elements.push(element(xml, node, &source, parent.as_ref())?);
        let first_child = pending.len();
        let is_particles = node.name().eq_ignore_ascii_case(PARTICLES);
        pending.extend(node.children().map(|child| {
            (
                child,
                Some(Parent {
                    source: source.clone(),
                    is_particles,
                }),
            )
        }));
        pending
            .get_mut(first_child..)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?
            .reverse();
    }
    Ok(elements)
}

fn element(
    xml: &EntryXml<'_, '_, '_>,
    node: Root<'_>,
    source: &XmlNodeSource,
    parent: Option<&Parent>,
) -> Result<ParticleLibraryElement, CatalogError> {
    let sources = xml.capture().source_uses();
    let selected = source.selection()?;
    let node_use = selected.as_slice();
    let complete = !xml.is_lossy();
    let parent_node_index = match (parent, selected.as_ref()) {
        (Some(parent), Some(child)) => sources.value(
            SourceValue::Present(parent.source.index()),
            &[child.clone(), parent.source.selected()?],
            complete,
        ),
        (Some(parent), None) => {
            sources.value(SourceValue::Present(parent.source.index()), &[], false)
        }
        (None, _) => sources.value(SourceValue::Absent, node_use, complete),
    };
    let name = match sources.evidence_mode() {
        EvidenceMode::Checked => xml
            .name(node)?
            .retain_in(xml.capture())?
            .into_cell(sources)
            .map(|text| text.as_str().to_owned()),
        EvidenceMode::ValuesOnly => {
            sources.value(SourceValue::Present(node.name().to_owned()), &[], false)
        }
    };
    let rain_occlusion = (node.name().eq_ignore_ascii_case(PARAMS)
        && parent.is_some_and(|parent| parent.is_particles))
    .then(|| rain_occlusion(xml, node))
    .transpose()?;
    Ok(ParticleLibraryElement {
        node_index: sources.value(SourceValue::Present(source.index()), node_use, complete),
        parent_node_index,
        name,
        attributes: xml.sourced_attributes(node)?,
        text: xml.sourced_text(node)?,
        rain_occlusion,
    })
}

fn rain_occlusion(
    xml: &EntryXml<'_, '_, '_>,
    node: Root<'_>,
) -> Result<SourcedValue<bool>, CatalogError> {
    let sources = xml.capture().source_uses();
    let value = match attribute(node, RAIN_OCCLUSION).map(str::trim) {
        None => SourceValue::Absent,
        Some("1" | "true") => SourceValue::Present(true),
        Some("0" | "false") => SourceValue::Present(false),
        Some(_) => SourceValue::Invalid,
    };
    let proof = (sources.evidence_mode() == EvidenceMode::Checked)
        .then(|| {
            xml.attribute_source(node, RAIN_OCCLUSION)?
                .observe(SourceUseRole::Conversion)
        })
        .transpose()?;
    Ok(sources.value(value, proof.as_slice(), !xml.is_lossy()))
}
