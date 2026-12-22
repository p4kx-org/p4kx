// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::iter;
use std::sync::Arc;

use p4kx_assembly::is_external_child_value;
use p4kx_extraction::{
    Guid, SharedFieldOrigin, SourceUse, SourceUseRole, SourceUses, SourceValue, SourcedValue,
};

use super::terrain::Radius;
use crate::CatalogError;
use crate::catalog_read::original::{
    AuthoredEntryPath, EntryXml, XmlAttributeSource, XmlNodeSource,
};
use crate::guid_text::CatalogGuid;
use crate::starmap_containers::jump_endpoint::JumpChild;
use crate::starmap_xml::{Root, attribute};

#[derive(Debug)]
pub(crate) struct ChildOrigins {
    complete: bool,
    node: XmlNodeSource,
    list: XmlNodeSource,
    position: XmlAttributeSource,
    rotation: XmlAttributeSource,
    record: XmlAttributeSource,
    entity: ChildText,
    label: ChildText,
    jump_fields: Option<Box<JumpFields>>,
}

impl ChildOrigins {
    pub(crate) fn capture(
        xml: &EntryXml<'_, '_, '_>,
        list: &XmlNodeSource,
        child: Root<'_>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            complete: !xml.is_lossy(),
            node: xml.node_source(child)?,
            list: list.clone(),
            position: xml.attribute_source(child, "pos")?,
            rotation: xml.attribute_source(child, "rot")?,
            record: xml.attribute_source(child, "starMapRecord")?,
            entity: ChildText::read(xml, child, "entityName")?,
            label: ChildText::read(xml, child, "label")?,
            jump_fields: if attribute(child, "starMapRecord").is_some() {
                Some(Box::new(JumpFields {
                    guid: ChildText::read(xml, child, "guid")?,
                    class_guid: ChildText::read(xml, child, "classGuid")?,
                    external: xml.attribute_source(child, "external")?,
                    unusable_external_name: (attribute(child, "external")
                        .is_some_and(is_external_child_value)
                        && attribute(child, "name").is_none_or(str::is_empty))
                    .then(|| xml.attribute_source(child, "name"))
                    .transpose()?,
                }))
            } else {
                None
            },
        })
    }

    pub(crate) fn external_selector(&self) -> Result<SourceUse, CatalogError> {
        let Some(fields) = &self.jump_fields else {
            return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
        };
        fields.external.observe(SourceUseRole::Selector)
    }

    pub(crate) fn unusable_external_name(&self) -> Result<Option<SourceUse>, CatalogError> {
        self.jump_fields
            .as_ref()
            .and_then(|fields| fields.unusable_external_name.as_ref())
            .map(|name| name.observe(SourceUseRole::Selector))
            .transpose()
    }

    pub(crate) fn record_selector(&self) -> Result<SourceUse, CatalogError> {
        self.record.observe(SourceUseRole::Selector)
    }

    pub(crate) fn jump_declaration(&self, sources: &SourceUses) -> Result<JumpChild, CatalogError> {
        let Some(fields) = &self.jump_fields else {
            return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
        };
        Ok(JumpChild {
            guid: fields.guid.guid(sources, self.complete)?,
            class_guid: fields.class_guid.guid(sources, self.complete)?,
            entity_name: self.entity.project(sources, self.complete)?,
        })
    }

    pub(crate) fn entity_name(&self) -> Option<&str> {
        self.entity.value.as_deref()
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
            value: attribute(child, field).map(str::to_owned),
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

    fn project(
        &self,
        sources: &SourceUses,
        complete: bool,
    ) -> Result<SourcedValue<String>, CatalogError> {
        let value = self
            .value
            .clone()
            .map_or(SourceValue::Absent, SourceValue::Present);
        let source = self.source.observe(SourceUseRole::Payload)?;
        Ok(sources.value(value, &[source], complete))
    }
}

/// The authored names of the Child that declares an external occurrence.
pub(crate) struct ChildNames {
    pub(crate) label: SourcedValue<String>,
    pub(crate) entity_name: SourcedValue<String>,
}

impl ChildNames {
    pub(crate) fn from_route(
        route: Option<&PlacementStep>,
        root: &SourceUse,
        sources: &SourceUses,
    ) -> Result<Self, CatalogError> {
        let Some(step) = route else {
            let absent = sources.value(SourceValue::Absent, std::slice::from_ref(root), true);
            return Ok(Self {
                label: absent.clone(),
                entity_name: absent,
            });
        };
        let complete = step.original_complete();
        Ok(Self {
            label: step.child.label.project(sources, complete)?,
            entity_name: step.child.entity.project(sources, complete)?,
        })
    }
}

#[derive(Debug)]
pub(crate) struct PlacementStep {
    pub(crate) preceding: Option<Arc<Self>>,
    pub(crate) via: Option<AuthoredEntryPath>,
    pub(crate) child: Arc<ChildOrigins>,
    pub(crate) has_record: bool,
}

impl Drop for PlacementStep {
    fn drop(&mut self) {
        let mut preceding = self.preceding.take();
        while let Some(mut step) = preceding.and_then(Arc::into_inner) {
            preceding = step.preceding.take();
        }
    }
}

impl PlacementStep {
    pub(crate) fn steps(&self) -> impl Iterator<Item = &Self> {
        iter::successors(Some(self), |step| step.preceding.as_deref())
    }

    pub(crate) fn child_index(&self) -> u32 {
        self.child.node.index()
    }

    pub(crate) fn selection(&self, uses: &mut Vec<SourceUse>) -> Result<bool, CatalogError> {
        uses.push(self.child.list.selected()?);
        uses.push(self.child.node.selected()?);
        if let Some(via) = &self.via {
            let (selectors, known) = via.selector_inputs()?;
            uses.extend(selectors);
            return Ok(known && self.original_complete());
        }
        Ok(self.original_complete())
    }

    pub(crate) fn original_complete(&self) -> bool {
        self.child.complete
    }

    pub(crate) fn record_ancestor_uses(
        &self,
        uses: &mut Vec<SourceUse>,
    ) -> Result<(), CatalogError> {
        append_record_ancestors(self.steps(), uses)
    }

    pub(crate) fn position(&self, role: SourceUseRole) -> Result<SourceUse, CatalogError> {
        self.child.position.observe(role)
    }

    pub(crate) fn rotation(&self, role: SourceUseRole) -> Result<SourceUse, CatalogError> {
        self.child.rotation.observe(role)
    }

    pub(crate) fn position_uses(&self) -> Result<Vec<SourceUse>, CatalogError> {
        let mut uses = vec![self.position(SourceUseRole::Conversion)?];
        for step in self.steps().skip(1) {
            uses.push(step.position(SourceUseRole::Conversion)?);
            uses.push(step.rotation(SourceUseRole::Conversion)?);
        }
        Ok(uses)
    }
}

/// Observes the source selectors for one reached container route.
pub(crate) fn container_route_uses(
    root_inputs: &[SourceUse],
    route: Option<&PlacementStep>,
    declared: Option<&AuthoredEntryPath>,
) -> Result<(Vec<SourceUse>, bool), CatalogError> {
    let mut inputs = root_inputs.to_vec();
    let mut complete = true;
    for step in route.into_iter().flat_map(PlacementStep::steps) {
        complete &= step.selection(&mut inputs)?;
    }
    if let Some(declared) = declared {
        let (selectors, known) = declared.selector_inputs()?;
        inputs.extend(selectors);
        complete &= known;
    }
    Ok((inputs, complete))
}

/// The actual root choice and ordered Child route of one placement occurrence.
#[derive(Debug, Clone)]
pub(crate) struct PlacementProof {
    pub(crate) root: Arc<[SourceUse]>,
    pub(crate) last: Arc<PlacementStep>,
    pub(crate) radius: Option<Arc<Radius>>,
}

#[derive(Debug)]
pub(crate) enum PlacementEvidence {
    Selected(PlacementProof),
    Ambiguous(Arc<[PlacementProof; 2]>),
}

impl PlacementEvidence {
    pub(crate) fn shared(
        &self,
        sources: &SourceUses,
        owner: Option<SourceUse>,
    ) -> Result<SharedFieldOrigin, CatalogError> {
        let mut uses = Vec::new();
        uses.extend(owner);
        let complete = match self {
            Self::Selected(proof) => proof.route_uses(&mut uses)?,
            Self::Ambiguous(pair) => {
                let mut complete = true;
                for proof in pair.iter() {
                    complete &= proof.route_uses(&mut uses)?;
                    uses.extend(proof.position_uses()?);
                }
                complete
            }
        };
        Ok(sources.shared_origin(&uses, complete))
    }

    pub(crate) fn parent_selection_inputs(&self) -> Result<Vec<SourceUse>, CatalogError> {
        let Self::Selected(proof) = self else {
            return Ok(Vec::new());
        };
        let mut uses = Vec::new();
        for step in proof.last.steps() {
            uses.push(step.position(SourceUseRole::Selector)?);
            uses.push(step.rotation(SourceUseRole::Selector)?);
        }
        Ok(uses)
    }

    pub(crate) fn parent_complete(&self) -> bool {
        let complete =
            |proof: &PlacementProof| proof.last.steps().all(PlacementStep::original_complete);
        match self {
            Self::Selected(proof) => complete(proof),
            Self::Ambiguous(pair) => pair.iter().all(complete),
        }
    }

    pub(crate) fn uses(&self, field: PlacementField) -> Result<Vec<SourceUse>, CatalogError> {
        match self {
            Self::Selected(proof) => proof.uses(field),
            Self::Ambiguous(_) => Ok(Vec::new()),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PlacementField {
    System,
    Entity,
    Parent,
    Position,
}

impl PlacementProof {
    fn route_uses(&self, uses: &mut Vec<SourceUse>) -> Result<bool, CatalogError> {
        uses.extend_from_slice(&self.root);
        let mut complete = true;
        for step in self.last.steps() {
            complete &= step.selection(uses)?;
        }
        uses.push(self.last.child.record.observe(SourceUseRole::Selector)?);
        Ok(complete)
    }

    fn uses(&self, field: PlacementField) -> Result<Vec<SourceUse>, CatalogError> {
        match field {
            PlacementField::System => Ok(Vec::new()),
            PlacementField::Entity => Ok(vec![
                self.last
                    .child
                    .entity
                    .source
                    .observe(SourceUseRole::Payload)?,
            ]),
            PlacementField::Parent => self.parent_uses(),
            PlacementField::Position => self.position_uses(),
        }
    }

    fn parent_uses(&self) -> Result<Vec<SourceUse>, CatalogError> {
        let mut uses = Vec::new();
        append_record_ancestors(self.last.steps().skip(1), &mut uses)?;
        Ok(uses)
    }

    fn position_uses(&self) -> Result<Vec<SourceUse>, CatalogError> {
        self.last.position_uses()
    }
}

fn append_record_ancestors<'route>(
    steps: impl Iterator<Item = &'route PlacementStep>,
    uses: &mut Vec<SourceUse>,
) -> Result<(), CatalogError> {
    for step in steps {
        let role = if step.has_record {
            SourceUseRole::Conversion
        } else {
            SourceUseRole::Selector
        };
        uses.push(step.child.record.observe(role)?);
        if step.has_record {
            break;
        }
    }
    Ok(())
}
