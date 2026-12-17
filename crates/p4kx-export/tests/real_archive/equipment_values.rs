// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::equipment::{
    ItemDefinitionComponentKind, ItemDefinitionSnapshot, LoadoutOwnerKind, LoadoutOwnerSnapshot,
    LoadoutPort,
};
use p4kx_export::catalog_queries::part_index::PartIndexEntry;
use p4kx_export::catalog_queries::slot_owner::{Slot, SlotOwner};
use p4kx_export::catalog_queries::{CanonicalText, PublicNameRef};
use p4kx_extraction::{Guid, RecordTree, Value};
use serde_json::Value as Json;

use super::Check;

#[derive(Debug, PartialEq, Eq)]
struct Translation {
    source: Option<String>,
    display: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Name {
    id: Option<String>,
    key: Option<String>,
    translations: Option<BTreeMap<String, Translation>>,
}

impl Name {
    pub(super) fn read(text: &CanonicalText<'_, PublicNameRef>) -> Self {
        let translations = text.translations().value().map(|forms| {
            let mut rows = BTreeMap::new();
            for (language, form) in forms {
                let value = Translation {
                    source: form.source_text.value().map(ToString::to_string),
                    display: form.display_text.value().map(ToString::to_string),
                };
                rows.insert(language.clone(), value);
            }
            rows
        });
        Self {
            id: text
                .id()
                .value()
                .map(|reference| reference.as_str().to_owned()),
            key: text.key().value().copied().map(str::to_owned),
            translations,
        }
    }

    pub(super) fn resolve<'read, 'source: 'read>(
        id: Option<&PublicNameRef>,
        lookup: impl FnOnce(&PublicNameRef) -> Option<&'read CanonicalText<'source, PublicNameRef>>,
    ) -> Option<Self> {
        let id = id?;
        let name = lookup(id).map(Self::read);
        assert_eq!(
            name.as_ref().and_then(|row| row.id.as_deref()),
            Some(id.as_str()),
            "public name lookup"
        );
        name
    }
}

pub(super) fn attachment_tags<'source>(tree: &RecordTree<'source>) -> Option<&'source str> {
    let Value::Array(components) = tree.field("Components")? else {
        return None;
    };
    for value in components {
        let Value::Struct(component) = value else {
            continue;
        };
        if component.type_name() != "SAttachableComponentParams" {
            continue;
        }
        let Value::Struct(definition) = component.field("AttachDef")? else {
            return None;
        };
        return match definition.field("Tags")? {
            Value::String(tags) | Value::Enum(tags) => Some(tags),
            _ => None,
        };
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Part {
    pub(super) guid: Guid,
    class: Option<String>,
    name: Option<Name>,
    item_type: Option<String>,
    subtype: Option<String>,
    size: Json,
    grade: Json,
    tags: Option<String>,
    required_tags: Option<String>,
}

impl Part {
    pub(super) fn compact(entry: &PartIndexEntry<'_>) -> Check<Self> {
        Ok(Self {
            guid: entry.guid,
            class: entry.class_name.map(str::to_owned),
            name: entry.name.map(Name::read),
            item_type: entry.item_type.map(str::to_owned),
            subtype: entry.item_subtype.map(str::to_owned),
            size: serde_json::to_value(entry.size)?,
            grade: serde_json::to_value(entry.grade)?,
            tags: entry.tags.map(str::to_owned),
            required_tags: entry.required_tags.map(str::to_owned),
        })
    }

    pub(super) fn full(snapshot: &ItemDefinitionSnapshot<'_>, index: u32) -> Check<Self> {
        let [row] = snapshot.rows() else {
            return Err("expected one Item definition".into());
        };
        assert_eq!(
            row.source().record_index().value(),
            Some(&index),
            "part index"
        );
        let components = row.components().value().ok_or("missing item components")?;
        let mut purchase = None;
        let mut first = None;
        for component in components {
            match component.body() {
                ItemDefinitionComponentKind::Attachment(value) => {
                    first = Some(value);
                    break;
                }
                ItemDefinitionComponentKind::Purchasable(value) => {
                    purchase.get_or_insert(value);
                }
                _ => {}
            }
        }
        let fit = first.and_then(|value| value.value());
        let id = if first.is_some() {
            fit.and_then(|value| value.localization().value())
                .and_then(|locale| locale.name().value())
        } else {
            purchase.and_then(|value| value.display_name().value())
        };
        Ok(Self {
            guid: *row.source().guid().value().ok_or("missing part GUID")?,
            class: row
                .source()
                .class_name()
                .value()
                .copied()
                .map(str::to_owned),
            name: Name::resolve(id, |reference| snapshot.public_name(reference)),
            item_type: fit
                .and_then(|value| value.item_type().value())
                .copied()
                .map(str::to_owned),
            subtype: fit
                .and_then(|value| value.item_subtype().value())
                .copied()
                .map(str::to_owned),
            size: serde_json::to_value(fit.and_then(|value| value.size().value()))?,
            grade: serde_json::to_value(fit.and_then(|value| value.grade().value()))?,
            tags: fit
                .and_then(|value| value.tags().value())
                .copied()
                .map(str::to_owned),
            required_tags: fit
                .and_then(|value| value.required_tags().value())
                .copied()
                .map(str::to_owned),
        })
    }
}

pub(super) struct Owner {
    record_index: u32,
    guid: Guid,
    kind: LoadoutOwnerKind,
    complete: bool,
    slots: Option<Vec<Port>>,
}

impl Owner {
    pub(super) fn read(owner: &SlotOwner<'_>) -> Self {
        Self {
            record_index: owner.record_index,
            guid: owner.entity_guid,
            kind: owner.entity_kind,
            complete: owner.dependencies_complete,
            slots: owner
                .slots
                .map(|rows| rows.iter().map(Port::read).collect()),
        }
    }

    pub(super) fn compare(&self, owner: &LoadoutOwnerSnapshot) -> Check {
        let record = self.record_index;
        assert_eq!(record, owner.record_index, "physical owner order");
        assert_eq!(self.guid, owner.entity_guid, "owner GUID at {record}");
        assert_eq!(self.kind, owner.entity_kind, "owner kind at {record}");
        assert_eq!(
            self.complete,
            owner.dependencies.is_complete(),
            "dependencies at {record}"
        );
        assert_eq!(
            self.slots.is_some(),
            owner.row.is_some(),
            "row presence at {record}"
        );
        if let (Some(slots), Some(row)) = (&self.slots, &owner.row) {
            let mut next = 0;
            compare_ports(record, slots, row.ports(), None, &mut next)?;
            assert_eq!(next, slots.len(), "slot count at {record}");
        }
        Ok(())
    }
}

struct Port {
    parent: Option<usize>,
    name: Option<String>,
    min_size: Option<u32>,
    max_size: Option<u32>,
    flags: Vec<String>,
    tags: Vec<String>,
    required_tags: Vec<String>,
    item_guid: Option<Guid>,
    item_class: Option<String>,
    docked: bool,
    types: Vec<(Option<String>, Vec<String>)>,
}

impl Port {
    fn read(slot: &Slot<'_>) -> Self {
        Self {
            parent: slot.parent,
            name: slot.name.map(str::to_owned),
            min_size: slot.min_size,
            max_size: slot.max_size,
            flags: slot.flags.to_vec(),
            tags: slot.port_tags.to_vec(),
            required_tags: slot.required_tags.to_vec(),
            item_guid: slot.item_guid,
            item_class: slot.item_class_name.map(str::to_owned),
            docked: slot.docked_vehicle,
            types: slot
                .types()
                .map(|kind| (kind.item_type.map(str::to_owned), kind.sub_types.to_vec()))
                .collect(),
        }
    }
}

fn compare_ports(
    record: u32,
    slots: &[Port],
    ports: &[LoadoutPort],
    parent: Option<usize>,
    next: &mut usize,
) -> Check {
    for port in ports {
        let i = *next;
        let slot = slots
            .get(i)
            .ok_or_else(|| format!("missing slot {record}/{i}"))?;
        assert_eq!(slot.parent, parent, "parent at {record}/{i}");
        assert_eq!(
            slot.name.as_ref(),
            port.name().value(),
            "name at {record}/{i}"
        );
        assert_eq!(slot.min_size, port.min_size(), "minimum at {record}/{i}");
        assert_eq!(slot.max_size, port.max_size(), "maximum at {record}/{i}");
        assert_eq!(slot.flags, port.flags(), "flags at {record}/{i}");
        assert_eq!(slot.tags, port.port_tags(), "tags at {record}/{i}");
        assert_eq!(
            slot.required_tags,
            port.required_tags(),
            "requirements at {record}/{i}"
        );
        assert_eq!(slot.item_guid, port.item_guid(), "item at {record}/{i}");
        assert_eq!(
            slot.item_class.as_deref(),
            port.item_class_name(),
            "class at {record}/{i}"
        );
        assert_eq!(slot.docked, port.docked_vehicle(), "docked at {record}/{i}");
        assert_eq!(
            slot.types.len(),
            port.types().len(),
            "type count at {record}/{i}"
        );
        for ((label, subtypes), kind) in slot.types.iter().zip(port.types()) {
            assert_eq!(
                label.as_ref(),
                kind.source_item_type().value(),
                "type at {record}/{i}"
            );
            assert_eq!(subtypes, kind.sub_types(), "subtypes at {record}/{i}");
        }
        *next += 1;
        compare_ports(record, slots, port.ports(), Some(i), next)?;
    }
    Ok(())
}
