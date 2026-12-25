// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    EvidenceMode, Guid, SourceUse, SourceUseRole, SourceUses, SourceValue, SourcedValue,
};

use super::PlacementStep;
use crate::catalog_read::original::{EntryXml, XmlAttributeSource, XmlNodeSource};
use crate::guid_text::CatalogGuid;
use crate::starmap_containers::jump_endpoint::JumpChild;
use crate::starmap_xml::{self, Root};
use crate::{CatalogError, ExportAccountingError};

#[derive(Debug)]
pub(crate) struct ChildOrigins {
    pub(super) node: XmlNodeSource,
    entity_name: Option<String>,
    label: Option<String>,
    proof: Option<ChildProof>,
}

#[derive(Debug)]
pub(super) struct ChildProof {
    pub(super) complete: bool,
    pub(super) list: XmlNodeSource,
    pub(super) position: XmlAttributeSource,
    pub(super) rotation: XmlAttributeSource,
    pub(super) record: XmlAttributeSource,
    pub(super) entity: XmlAttributeSource,
    label: XmlAttributeSource,
    jump_fields: Option<Box<JumpFields>>,
}

impl ChildOrigins {
    pub(crate) fn capture(
        xml: &EntryXml<'_, '_, '_>,
        list: &XmlNodeSource,
        child: Root<'_>,
        evidence: EvidenceMode,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            node: xml.node_source(child)?,
            entity_name: starmap_xml::attribute(child, "entityName").map(str::to_owned),
            label: starmap_xml::attribute(child, "label").map(str::to_owned),
            proof: (evidence == EvidenceMode::Checked)
                .then(|| ChildProof::capture(xml, list, child))
                .transpose()?,
        })
    }

    pub(super) fn proof(&self) -> Result<&ChildProof, CatalogError> {
        self.proof
            .as_ref()
            .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into())
    }

    pub(super) fn complete(&self) -> bool {
        self.proof.as_ref().is_some_and(|proof| proof.complete)
    }

    pub(crate) fn external_selector(&self) -> Result<SourceUse, CatalogError> {
        let Some(fields) = &self.proof()?.jump_fields else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        fields.external.observe(SourceUseRole::Selector)
    }

    pub(crate) fn unusable_external_name(&self) -> Result<Option<SourceUse>, CatalogError> {
        self.proof()?
            .jump_fields
            .as_ref()
            .and_then(|fields| fields.unusable_external_name.as_ref())
            .map(|name| name.observe(SourceUseRole::Selector))
            .transpose()
    }

    pub(crate) fn record_selector(&self) -> Result<SourceUse, CatalogError> {
        self.proof()?.record.observe(SourceUseRole::Selector)
    }

    pub(crate) fn jump_declaration(&self, sources: &SourceUses) -> Result<JumpChild, CatalogError> {
        let Some(fields) = &self.proof()?.jump_fields else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        Ok(JumpChild {
            guid: fields.guid.guid(sources, self.complete())?,
            class_guid: fields.class_guid.guid(sources, self.complete())?,
            entity_name: self.project_entity(sources)?,
        })
    }

    fn project_entity(&self, sources: &SourceUses) -> Result<SourcedValue<String>, CatalogError> {
        let proof = self.proof()?;
        project_text(self.entity_name(), &proof.entity, sources, proof.complete)
    }

    pub(crate) fn entity_name(&self) -> Option<&str> {
        self.entity_name.as_deref()
    }
}

impl ChildProof {
    fn capture(
        xml: &EntryXml<'_, '_, '_>,
        list: &XmlNodeSource,
        child: Root<'_>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            complete: !xml.is_lossy(),
            list: list.clone(),
            position: xml.attribute_source(child, "pos")?,
            rotation: xml.attribute_source(child, "rot")?,
            record: xml.attribute_source(child, "starMapRecord")?,
            entity: xml.attribute_source(child, "entityName")?,
            label: xml.attribute_source(child, "label")?,
            jump_fields: if starmap_xml::attribute(child, "starMapRecord").is_some() {
                Some(Box::new(JumpFields {
                    guid: ChildText::read(xml, child, "guid")?,
                    class_guid: ChildText::read(xml, child, "classGuid")?,
                    external: xml.attribute_source(child, "external")?,
                    unusable_external_name: (starmap_xml::attribute(child, "external")
                        .is_some_and(p4kx_assembly::is_external_child_value)
                        && starmap_xml::attribute(child, "name").is_none_or(str::is_empty))
                    .then(|| xml.attribute_source(child, "name"))
                    .transpose()?,
                }))
            } else {
                None
            },
        })
    }
}

#[derive(Debug)]
struct JumpFields {
    guid: ChildText,
    class_guid: ChildText,
    external: XmlAttributeSource,
    unusable_external_name: Option<XmlAttributeSource>,
}

#[derive(Debug)]
struct ChildText {
    value: Option<String>,
    source: XmlAttributeSource,
}

impl ChildText {
    fn read(
        xml: &EntryXml<'_, '_, '_>,
        child: Root<'_>,
        field: &'static str,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            value: starmap_xml::attribute(child, field).map(str::to_owned),
            source: xml.attribute_source(child, field)?,
        })
    }

    fn guid(
        &self,
        sources: &SourceUses,
        complete: bool,
    ) -> Result<SourcedValue<CatalogGuid>, CatalogError> {
        let value = self.value.as_deref().map_or(SourceValue::Absent, |raw| {
            raw.trim()
                .parse::<Guid>()
                .ok()
                .filter(|guid| *guid != Guid::default())
                .map_or(SourceValue::Invalid, |guid| {
                    SourceValue::Present(CatalogGuid(guid))
                })
        });
        Ok(sources.value(
            value,
            &[self.source.observe(SourceUseRole::Conversion)?],
            complete,
        ))
    }
}

fn project_text(
    value: Option<&str>,
    source: &XmlAttributeSource,
    sources: &SourceUses,
    complete: bool,
) -> Result<SourcedValue<String>, CatalogError> {
    let value = value.map_or(SourceValue::Absent, |value| {
        SourceValue::Present(value.to_owned())
    });
    Ok(sources.value(value, &[source.observe(SourceUseRole::Payload)?], complete))
}

/// The authored names of the Child that declares an external occurrence.
pub(crate) struct ChildNames {
    pub(crate) label: SourcedValue<String>,
    pub(crate) entity_name: SourcedValue<String>,
}

impl ChildNames {
    pub(crate) fn from_route(
        route: Option<&PlacementStep>,
        root: &[SourceUse],
        sources: &SourceUses,
    ) -> Result<Self, CatalogError> {
        let Some(step) = route else {
            let absent = sources.value(SourceValue::Absent, root, true);
            return Ok(Self {
                label: absent.clone(),
                entity_name: absent,
            });
        };
        if sources.evidence_mode() == EvidenceMode::ValuesOnly {
            let text = |value: Option<&str>| {
                sources.value(
                    value
                        .map(str::to_owned)
                        .map_or(SourceValue::Absent, SourceValue::Present),
                    &[],
                    false,
                )
            };
            return Ok(Self {
                label: text(step.child.label.as_deref()),
                entity_name: text(step.child.entity_name.as_deref()),
            });
        }
        let proof = step.child.proof()?;
        Ok(Self {
            label: project_text(
                step.child.label.as_deref(),
                &proof.label,
                sources,
                proof.complete,
            )?,
            entity_name: step.child.project_entity(sources)?,
        })
    }
}
