// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_dataforge::{StructValue, Value};
use p4kx_extraction::{DataForgeOrigin, SourceValue};

use crate::port_sub_helper::{self, PortSubHelper, PortSubHelpers};
use crate::read::{as_struct, struct_field, struct_items, text, texts, unsigned, xyz};

const ATTACHMENT_PREFIX: &str = "SItemPortDefAttachmentImplementation";
const SKIN_ATTACHMENT: &str = "Skin";

/// The definition of an item port in an Entity Record (`SItemPortDef`): what it takes and where
/// it sits.
#[derive(Debug, Clone, PartialEq)]
pub struct PortDefinition {
    pub(crate) position: PortDefinitionPosition,
    pub(crate) forge_origin: Option<Arc<DataForgeOrigin>>,
    pub(crate) display_name: String,
    pub(crate) flags: String,
    pub(crate) min_size: Option<u32>,
    pub(crate) max_size: Option<u32>,
    pub(crate) types: Vec<PortType>,
    pub(crate) port_tags: String,
    pub(crate) required_tags: String,
    pub(crate) requires_attachment_tags: bool,
    pub(crate) transform: Option<PortTransform>,
    pub(crate) helper_tree: PortSubHelpers,
    pub(crate) skin: bool,
    no_rotation: SourceValue<bool>,
    pub(crate) detach_direction: [f32; 3],
}

impl PortDefinition {
    /// Returns the physical Record, component and port occurrence.
    #[must_use]
    pub const fn position(&self) -> PortDefinitionPosition {
        self.position
    }

    /// Returns whether the authored entity attachment flag is true.
    #[must_use]
    pub const fn no_rotation(&self) -> bool {
        matches!(self.no_rotation, SourceValue::Present(true))
    }

    /// Returns the original rotation constraint and its source state.
    #[must_use]
    pub const fn no_rotation_source(&self) -> &SourceValue<bool> {
        &self.no_rotation
    }

    /// Returns the direction in which the item leaves the port when detached, `[x, y, z]` as
    /// stored.
    #[must_use]
    pub const fn detach_direction(&self) -> [f32; 3] {
        self.detach_direction
    }

    /// Returns the tags the port offers, as stored: words separated by white space.
    #[must_use]
    pub fn port_tags(&self) -> &str {
        &self.port_tags
    }

    /// Returns the tags an item must carry to fit the port, as stored: words separated by white
    /// space.
    #[must_use]
    pub fn required_tags(&self) -> &str {
        &self.required_tags
    }

    /// Returns the display name, a localisation key such as `@LOC_EMPTY`.
    #[must_use]
    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    /// Returns the flags as stored, e.g. `invisible uneditable`.
    #[must_use]
    pub fn flags(&self) -> &str {
        &self.flags
    }

    /// Returns the smallest item size the port takes, or `None` when the Record gives none.
    #[must_use]
    pub const fn min_size(&self) -> Option<u32> {
        self.min_size
    }

    /// Returns the largest item size the port takes, or `None` when the Record gives none.
    #[must_use]
    pub const fn max_size(&self) -> Option<u32> {
        self.max_size
    }

    /// Returns the item types the port takes, in stored order.
    #[must_use]
    pub fn types(&self) -> &[PortType] {
        &self.types
    }

    /// Returns whether the item is a skin, drawn in the parent's bind pose whatever the helper and
    /// the offset say; independent of whether the Record gives a helper.
    #[must_use]
    pub const fn is_skin(&self) -> bool {
        self.skin
    }

    /// Returns the root attachment helper's transform.
    #[must_use]
    pub const fn transform(&self) -> Option<&PortTransform> {
        self.transform.as_ref()
    }

    /// Returns the root helper's authored tag selector.
    #[must_use]
    pub fn root_helper_tags(&self) -> Option<&str> {
        self.helper_tree.root_tags.text()
    }

    /// Returns the authored subhelpers in depth-first source order.
    #[must_use]
    pub fn sub_helpers(&self) -> &[PortSubHelper] {
        &self.helper_tree.nodes
    }
}

/// Original coordinates of one DataForge item port definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PortDefinitionPosition {
    pub(crate) record: u32,
    pub(crate) component: usize,
    pub(crate) port: usize,
}

impl PortDefinitionPosition {
    /// Returns the physical Entity Record index.
    #[must_use]
    pub const fn record_index(self) -> u32 {
        self.record
    }

    /// Returns the original ordinal in the Record's Components array.
    #[must_use]
    pub const fn component_ordinal(self) -> usize {
        self.component
    }

    /// Returns the original ordinal in the component's Ports array.
    #[must_use]
    pub const fn port_ordinal(self) -> usize {
        self.port
    }
}

/// One item type a port takes, e.g. `WeaponGun` with the sub-type `Gun`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortType {
    name: Option<String>,
    pub(crate) sub_types: Vec<String>,
}

impl PortType {
    /// Returns the type name.
    #[must_use]
    pub fn name(&self) -> &str {
        self.declared_name().unwrap_or_default()
    }

    /// Returns the original type text, distinguishing an empty name from an unavailable name.
    #[must_use]
    pub fn declared_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Returns the sub-types; empty when the port takes every sub-type.
    #[must_use]
    pub fn sub_types(&self) -> &[String] {
        &self.sub_types
    }
}

/// Where a port sits: the helper of the parent's geometry it attaches to and the offset from it.
#[derive(Debug, Clone, PartialEq)]
pub struct PortTransform {
    pub(crate) attachment: String,
    pub(crate) helper: String,
    pub(crate) offset_helper: String,
    pub(crate) position: [f32; 3],
    pub(crate) rotation: [f32; 3],
    offset_fields: [bool; 2],
}

impl PortTransform {
    /// Returns how the item attaches, e.g. `Bone`, `Entity`, `Skin` or `StatObj`.
    #[must_use]
    pub fn attachment(&self) -> &str {
        &self.attachment
    }

    /// Returns the name of the helper in the parent's geometry; empty when it gives none.
    #[must_use]
    pub fn helper(&self) -> &str {
        &self.helper
    }

    /// Returns the name of the helper in the item's geometry placed on the port; usually empty.
    #[must_use]
    pub fn offset_helper(&self) -> &str {
        &self.offset_helper
    }

    /// Returns the offset from the helper in metres, `[x, y, z]`.
    #[must_use]
    pub const fn position(&self) -> [f32; 3] {
        self.position
    }

    pub(crate) const fn offset_fields(&self) -> [bool; 2] {
        self.offset_fields
    }

    /// Returns the rotation from the helper in degrees as stored, `[x, y, z]`.
    #[must_use]
    pub const fn rotation(&self) -> [f32; 3] {
        self.rotation
    }

    pub(crate) fn read(node: &StructValue<'_>, attachment: &str) -> Option<Self> {
        let helper = struct_field(node, "Helper")?;
        let offset = struct_field(helper, "Offset");
        let position = offset.and_then(|offset| struct_field(offset, "Position"));
        let rotation = offset.and_then(|offset| struct_field(offset, "Rotation"));
        Some(Self {
            attachment: attachment.to_owned(),
            helper: text(helper, "Name").to_owned(),
            offset_helper: text(helper, "ItemOffsetHelperName").to_owned(),
            position: xyz(position),
            rotation: xyz(rotation),
            offset_fields: [position.is_some(), rotation.is_some()],
        })
    }
}

/// Reads one `SItemPortDef`.
pub(crate) fn read_definition(
    port: &StructValue<'_>,
    position: PortDefinitionPosition,
) -> PortDefinition {
    let attachment_value = port.field("AttachmentImplementation");
    let attachment = attachment_value.and_then(as_struct);
    let helper = attachment.and_then(|attachment| struct_field(attachment, "Helper"));
    let kind = attachment.map_or("", attachment_kind);
    PortDefinition {
        position,
        forge_origin: None,
        display_name: text(port, "DisplayName").to_owned(),
        flags: text(port, "Flags").to_owned(),
        min_size: unsigned(port, "MinSize"),
        max_size: unsigned(port, "MaxSize"),
        types: struct_items(port, "Types")
            .map(|item_type| PortType {
                name: item_type
                    .field("Type")
                    .and_then(crate::read::optional_text)
                    .map(str::to_owned),
                sub_types: texts(item_type, "SubTypes"),
            })
            .collect(),
        port_tags: text(port, "PortTags").to_owned(),
        required_tags: text(port, "RequiredPortTags").to_owned(),
        requires_attachment_tags: crate::spec::has_tag_requirements(port.field("RequiredPortTags")),
        transform: helper.and_then(|helper| PortTransform::read(helper, kind)),
        helper_tree: port_sub_helper::read(attachment_value, kind),
        skin: kind == SKIN_ATTACHMENT,
        no_rotation: no_rotation_at_port(attachment_value),
        detach_direction: xyz(struct_field(port, "detachDirection")),
    }
}

fn no_rotation_at_port(attachment: Option<&Value<'_>>) -> SourceValue<bool> {
    match attachment {
        Some(Value::Struct(implementation)) => attachment_no_rotation(implementation),
        None | Some(Value::Null) => SourceValue::Absent,
        Some(Value::Error(_)) => SourceValue::Unreadable,
        _ => SourceValue::Invalid,
    }
}

/// Reads the authored rotation constraint of an attachment implementation.
#[must_use]
pub fn attachment_no_rotation(implementation: &StructValue<'_>) -> SourceValue<bool> {
    match implementation.field("constraintParams") {
        Some(Value::Struct(constraints)) => match constraints.field("noRotation") {
            Some(Value::Bool(value)) => SourceValue::Present(*value),
            Some(Value::Null) => SourceValue::Null,
            Some(Value::Error(_)) => SourceValue::Unreadable,
            None => SourceValue::Absent,
            _ => SourceValue::Invalid,
        },
        Some(Value::Null) => SourceValue::Null,
        Some(Value::Error(_)) => SourceValue::Unreadable,
        None => SourceValue::Absent,
        _ => SourceValue::Invalid,
    }
}

fn attachment_kind<'a>(attachment: &StructValue<'a>) -> &'a str {
    let kind = attachment.type_name();
    kind.strip_prefix(ATTACHMENT_PREFIX).unwrap_or(kind)
}
