// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{
    CancelToken, Guid, SourceUse, SourceUseRole, SourceUses, SourceValue, SourceValueState,
    SourcedValue,
};

use super::{COMPONENT, JumpGateEntity, JumpGateObject};
use crate::CatalogError;
use crate::catalog_query_session;
use crate::catalog_read::original::{EntryXml, PhysicalEntryRef};
use crate::guid_text::CatalogGuid;
use crate::starmap_containers::jump_endpoint;
use crate::starmap_parse::companion_inputs;
use crate::starmap_xml::{self, Node, Root};

pub(super) struct Entity {
    node_index: SourcedValue<u32>,
    guid: SourcedValue<CatalogGuid>,
    guid_text: SourcedValue<String>,
    offset: SourcedValue<String>,
    proof: Vec<SourceUse>,
}

impl Entity {
    pub(super) fn link(
        self,
        sources: &SourceUses,
        document: Option<&Objects>,
        editor: &SourcedValue<PhysicalEntryRef>,
    ) -> JumpGateEntity {
        let mut uses = self.proof;
        let mut matches = Vec::new();
        if let Some(document) = document {
            uses.extend(document.root.iter().cloned());
            if let Some(guid) = self.guid.value()
                && let Some(objects) = document.rows.get(&guid.0)
            {
                for matched in objects {
                    uses.extend(matched.selector.iter().cloned());
                    matches.push(matched.object.clone());
                }
            }
        }
        let state = match (self.guid.value(), document, matches.as_slice()) {
            (None, _, _) | (Some(_), Some(_), [_, _, ..]) => SourceValue::Invalid,
            (Some(_), Some(_), [selected]) => selected
                .node_index
                .value()
                .copied()
                .map_or(SourceValue::Invalid, SourceValue::Present),
            (Some(_), Some(_), []) => SourceValue::Absent,
            _ => match editor.state() {
                SourceValueState::Absent => SourceValue::Absent,
                SourceValueState::Invalid => SourceValue::Invalid,
                _ => SourceValue::Unreadable,
            },
        };
        let complete = editor.origin().source_set_complete();
        JumpGateEntity {
            node_index: self.node_index,
            cry_guid: self.guid,
            cry_guid_text: self.guid_text,
            offset_from_pivot: self.offset,
            matches: sources.value(SourceValue::Present(matches), &uses, complete),
            object: sources.value(state, &uses, complete),
            operating_entity: sources.value(SourceValue::Absent, &uses, false),
            operating_configurations: sources.value(SourceValue::Absent, &uses, false),
            object_uses: uses,
        }
    }
}

pub(super) fn entities(
    xml: &EntryXml<'_, '_, '_>,
    cancel: Option<&CancelToken>,
) -> Result<Option<Vec<Entity>>, CatalogError> {
    if xml.root().name() != COMPONENT {
        return Ok(None);
    }
    let mut output = Vec::new();
    for node in xml.root().children().filter(|node| node.name() == "Entity") {
        catalog_query_session::checkpoint(cancel)?;
        let fields = Fields { xml, node };
        let mut proof = Vec::new();
        proof.extend(xml.node_source(xml.root())?.selection()?);
        proof.extend(fields.input("CryGUID", SourceUseRole::Selector)?);
        output.push(Entity {
            node_index: fields.index()?,
            guid: fields.guid("CryGUID")?,
            guid_text: fields.text("CryGUID")?,
            offset: fields.text("offsetFromPivot")?,
            proof,
        });
    }
    Ok(Some(output))
}

pub(super) struct Objects {
    root: Option<SourceUse>,
    rows: HashMap<Guid, Vec<ObjectMatch>>,
}

struct ObjectMatch {
    object: JumpGateObject,
    selector: Option<SourceUse>,
}

pub(super) fn objects(
    xml: &EntryXml<'_, '_, '_>,
    cancel: Option<&CancelToken>,
) -> Result<Option<Objects>, CatalogError> {
    let root = xml.root();
    if root.name() != "ObjectContainer" {
        return Ok(None);
    }
    let mut rows: HashMap<Guid, Vec<ObjectMatch>> = HashMap::new();
    let mut pending = Vec::new();
    for layers in root.children().filter(|node| node.name() == "Layers") {
        pending.extend(layers.children().filter(|node| node.name() == "Layer"));
    }
    pending.reverse();
    while let Some(node) = pending.pop() {
        catalog_query_session::checkpoint(cancel)?;
        if node.name() == "Object" {
            let fields = Fields { xml, node };
            let guid = fields.guid("guid")?;
            if let Some(value) = guid.value() {
                rows.entry(value.0).or_default().push(ObjectMatch {
                    object: JumpGateObject {
                        node_index: fields.index()?,
                        guid,
                        class: fields.text("type")?,
                        class_use: fields.input("type", SourceUseRole::Selector)?,
                        name: fields.text("name")?,
                        tags: fields.text("tags")?,
                    },
                    selector: fields.input("guid", SourceUseRole::Selector)?,
                });
            }
        } else {
            let start = pending.len();
            pending.extend(
                node.children()
                    .filter(|item| matches!(item.name(), "Layer" | "Object")),
            );
            if let Some(added) = pending.get_mut(start..) {
                added.reverse();
            }
        }
    }
    Ok(Some(Objects {
        root: xml.node_source(root)?.selection()?,
        rows,
    }))
}

struct Fields<'a, 'read, 'capture, 'input, 'node> {
    xml: &'a EntryXml<'read, 'capture, 'input>,
    node: Root<'node>,
}

impl Fields<'_, '_, '_, '_, '_> {
    fn index(&self) -> Result<SourcedValue<u32>, CatalogError> {
        let source = self.xml.node_source(self.node)?;
        Ok(self.xml.capture().source_uses().value(
            SourceValue::Present(source.index()),
            source.selection()?.as_slice(),
            true,
        ))
    }

    fn input(
        &self,
        field: &'static str,
        role: SourceUseRole,
    ) -> Result<Option<SourceUse>, CatalogError> {
        companion_inputs::attribute(self.xml, self.node, field, role)
    }

    fn guid(&self, field: &'static str) -> Result<SourcedValue<CatalogGuid>, CatalogError> {
        let value = jump_endpoint::guid_value(starmap_xml::attribute(self.node, field));
        let used = self.input(field, SourceUseRole::Selector)?;
        Ok(self
            .xml
            .capture()
            .source_uses()
            .value(value, used.as_slice(), true))
    }

    fn text(&self, field: &'static str) -> Result<SourcedValue<String>, CatalogError> {
        let value = starmap_xml::attribute(self.node, field).map_or(SourceValue::Absent, |text| {
            SourceValue::Present(text.to_owned())
        });
        let used = self.input(field, SourceUseRole::Payload)?;
        Ok(self
            .xml
            .capture()
            .source_uses()
            .value(value, used.as_slice(), true))
    }
}
