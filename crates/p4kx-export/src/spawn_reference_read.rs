// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Reference, Step, StructValue, Value};

use super::Reader;
use crate::mission_layers::{items, one};
use crate::record_fields::text;
use crate::spawn_model::TagPaths;
use crate::spawn_tag_text::SpawnTagText;

impl<'x, 'f> Reader<'x, 'f> {
    /// Returns whether a weak reference names the original owning Record.
    pub(crate) fn owns(&self, target: &Reference<'_>) -> bool {
        self.owner == target.record_index() && self.owner_guid == target.guid()
    }

    /// Returns an interpreted weak target within this Record.
    pub(crate) fn owned_target(&self, target: &Reference<'_>) -> Option<&'x StructValue<'f>> {
        if !self.owns(target) {
            return None;
        }
        let origin = target.original_target();
        let steps = origin.instance_location()?.steps();
        let positions = origin.instance_positions()?;
        if steps.is_empty() || steps.len() != positions.len() {
            return None;
        }
        let mut cursor = Cursor::Struct(self.root);
        for (&step, &position) in steps.iter().zip(positions) {
            let index = usize::try_from(position).ok()?;
            let value = match (cursor, step) {
                (Cursor::Struct(parent), Step::Field(name)) => {
                    let field = parent.fields().get(index)?;
                    if field.name() != name {
                        return None;
                    }
                    field.value()
                }
                (Cursor::Array(items), Step::Element(element))
                    if u64::from(element) == position =>
                {
                    items.get(index)?
                }
                _ => return None,
            };
            cursor = match value {
                Value::Struct(owner) => Cursor::Struct(owner),
                Value::Array(items) => Cursor::Array(items),
                _ => return None,
            };
        }
        match cursor {
            Cursor::Struct(found) if found.type_name() == target.type_name() => Some(found),
            _ => None,
        }
    }

    /// Returns the tag paths of the `TagList` struct in the field `name`.
    pub(crate) fn tag_list(&self, parent: Option<&StructValue<'f>>, name: &str) -> TagPaths {
        self.tag_array(one(parent, name), "tags")
    }

    /// Returns the tag paths of the array of tag References in the field `name`.
    pub(crate) fn tag_array(&self, parent: Option<&StructValue<'f>>, name: &str) -> TagPaths {
        items(parent, name)
            .iter()
            .filter_map(|tag| self.path(tag).map(SpawnTagText::owned))
            .collect()
    }

    /// Returns the path of the tag `value` links to; the GUID text for a tag the tag database
    /// does not hold.
    pub(super) fn path(&self, value: &Value<'f>) -> Option<String> {
        match value {
            Value::Reference(target) if target.location().is_none() => Some(
                self.tags?
                    .path_of(target.guid())
                    .map_or_else(|| target.guid().to_string(), str::to_owned),
            ),
            _ => None,
        }
    }

    /// Returns the `missionVariableName` of every property the weak pointers in the array `name`
    /// point to inside this Record, in stored order; a pointer to nothing is left out.
    pub(crate) fn property_variables(
        &self,
        parent: Option<&StructValue<'f>>,
        name: &str,
    ) -> Vec<String> {
        items(parent, name)
            .iter()
            .filter_map(|pointer| self.variable_of(pointer))
            .collect()
    }

    pub(super) fn variable_of(&self, pointer: &Value<'f>) -> Option<String> {
        let Value::Reference(target) = pointer else {
            return None;
        };
        text(self.owned_target(target), "missionVariableName").map(str::to_owned)
    }
}

enum Cursor<'tree, 'source> {
    Struct(&'tree StructValue<'source>),
    Array(&'tree [Value<'source>]),
}
