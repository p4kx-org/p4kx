// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    EvidenceMode, SourceUse, SourceUseRole, SourceUses, SourceValue, SourcedValue,
};

use super::PlacementStep;
use crate::catalog_read::original::{EntryXml, XmlAttributeSource, XmlNodeSource};
use crate::guid_text::CatalogGuid;
use crate::starmap_containers::jump_endpoint::{self, JumpChild};
use crate::starmap_parse::DescriptorScope;
use crate::starmap_xml::{self, Root};
use crate::{CatalogError, ExportAccountingError};

#[derive(Debug)]
pub(crate) struct ChildOrigins {
    pub(super) node: XmlNodeSource,
    entity_name: Option<Arc<str>>,
    label: Option<String>,
    proof: Option<ChildProof>,
    jump: Option<Box<JumpFields>>,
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
    jump_fields: Option<Box<JumpProof>>,
}

impl ChildOrigins {
    pub(crate) fn capture(
        xml: &EntryXml<'_, '_, '_>,
        list: &XmlNodeSource,
        child: Root<'_>,
        scope: DescriptorScope,
    ) -> Result<Self, CatalogError> {
        let evidence = scope.placement_evidence();
        let has_record = (evidence == EvidenceMode::Checked || scope.reads_jump_endpoints())
            && starmap_xml::attribute(child, "starMapRecord").is_some();
        let invalid_target = has_record
            && starmap_xml::attribute(child, "external")
                .is_some_and(p4kx_assembly::is_external_child_value)
            && starmap_xml::attribute(child, "name").is_none_or(str::is_empty);
        let jump = (has_record && scope.reads_jump_endpoints()).then(|| {
            Box::new(JumpFields {
                guid: jump_endpoint::guid_value(starmap_xml::attribute(child, "guid")),
                class_guid: jump_endpoint::guid_value(starmap_xml::attribute(child, "classGuid")),
                invalid_target,
            })
        });
        Ok(Self {
            node: xml.node_source(child)?,
            entity_name: starmap_xml::attribute(child, "entityName").map(Arc::from),
            label: starmap_xml::attribute(child, "label").map(str::to_owned),
            proof: (evidence == EvidenceMode::Checked)
                .then(|| {
                    ChildProof::capture(xml, list, child, has_record.then_some(invalid_target))
                })
                .transpose()?,
            jump,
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

    fn jump(&self) -> Result<&JumpFields, CatalogError> {
        self.jump
            .as_deref()
            .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into())
    }

    pub(crate) fn invalid_jump_target(&self) -> Result<bool, CatalogError> {
        Ok(self.jump()?.invalid_target)
    }

    pub(crate) fn jump_declaration(&self, sources: &SourceUses) -> Result<JumpChild, CatalogError> {
        let fields = self.jump()?;
        let proof = self
            .proof
            .as_ref()
            .and_then(|source| source.jump_fields.as_deref());
        let guid = |value, source: Option<&XmlAttributeSource>| {
            let input = source
                .map(|source| source.observe(SourceUseRole::Conversion))
                .transpose()?;
            Ok::<_, CatalogError>(sources.value(value, input.as_slice(), self.complete()))
        };
        Ok(JumpChild {
            guid: guid(fields.guid.clone(), proof.map(|p| &p.guid))?,
            class_guid: guid(fields.class_guid.clone(), proof.map(|p| &p.class_guid))?,
            entity_name: self.project_entity(sources)?,
        })
    }

    fn project_entity(&self, sources: &SourceUses) -> Result<SourcedValue<String>, CatalogError> {
        project_text(
            self.entity_name.as_deref(),
            self.proof.as_ref().map(|proof| &proof.entity),
            sources,
            self.complete(),
        )
    }

    pub(crate) const fn entity_name(&self) -> Option<&Arc<str>> {
        self.entity_name.as_ref()
    }
}

impl ChildProof {
    fn capture(
        xml: &EntryXml<'_, '_, '_>,
        list: &XmlNodeSource,
        child: Root<'_>,
        invalid_target: Option<bool>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            complete: !xml.is_lossy(),
            list: list.clone(),
            position: xml.attribute_source(child, "pos")?,
            rotation: xml.attribute_source(child, "rot")?,
            record: xml.attribute_source(child, "starMapRecord")?,
            entity: xml.attribute_source(child, "entityName")?,
            label: xml.attribute_source(child, "label")?,
            jump_fields: if let Some(invalid_target) = invalid_target {
                Some(Box::new(JumpProof {
                    guid: xml.attribute_source(child, "guid")?,
                    class_guid: xml.attribute_source(child, "classGuid")?,
                    external: xml.attribute_source(child, "external")?,
                    unusable_external_name: invalid_target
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
    guid: SourceValue<CatalogGuid>,
    class_guid: SourceValue<CatalogGuid>,
    invalid_target: bool,
}

#[derive(Debug)]
struct JumpProof {
    guid: XmlAttributeSource,
    class_guid: XmlAttributeSource,
    external: XmlAttributeSource,
    unusable_external_name: Option<XmlAttributeSource>,
}

fn project_text(
    value: Option<&str>,
    source: Option<&XmlAttributeSource>,
    sources: &SourceUses,
    complete: bool,
) -> Result<SourcedValue<String>, CatalogError> {
    let value = value.map_or(SourceValue::Absent, |value| {
        SourceValue::Present(value.to_owned())
    });
    let input = source
        .map(|source| source.observe(SourceUseRole::Payload))
        .transpose()?;
    Ok(sources.value(value, input.as_slice(), complete))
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

        Ok(Self {
            label: project_text(
                step.child.label.as_deref(),
                step.child.proof.as_ref().map(|proof| &proof.label),
                sources,
                step.child.complete(),
            )?,
            entity_name: step.child.project_entity(sources)?,
        })
    }
}
