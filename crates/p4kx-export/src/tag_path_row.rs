// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::fmt::{self, Debug, Formatter};
use std::sync::Arc;

use p4kx_extraction::{CancelToken, FieldOrigin, Guid, SourceValue, SourcedValue};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Serialize, Serializer};

use super::path_capture::{NodeInputs, PathReceipts, PathUse};
use crate::CatalogError;
use crate::export_ledger::ExportAccountingError;
use crate::guid_text::CatalogGuid;
use crate::schema_fields::every_field_required;

/// One selected path and its shared original receipts.
pub struct TagPath {
    receipts: Arc<PathReceipts>,
    position: usize,
}

impl TagPath {
    pub(super) fn rows(
        receipts: &Arc<PathReceipts>,
        cancel: Option<&CancelToken>,
        include: Option<&dyn Fn(Guid, u32) -> bool>,
    ) -> Result<Vec<Self>, CatalogError> {
        let capacity = if include.is_none() { receipts.len() } else { 0 };
        let mut rows = Vec::with_capacity(capacity);
        for position in 0..receipts.len() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            if let Some(include) = include {
                let node = receipts
                    .get(position)
                    .ok_or(ExportAccountingError::ConflictingTagTrace)?;
                if !include(node.guid, node.record_index) {
                    continue;
                }
            }
            rows.push(Self {
                receipts: Arc::clone(receipts),
                position,
            });
        }
        Ok(rows)
    }

    /// Resolves the selected path and the original uses of its fields.
    ///
    /// # Errors
    /// Returns an accounting error when the path has no matching retained source.
    pub fn fields(&self) -> Result<TagPathRow<'_>, CatalogError> {
        let node = self.node()?;
        let tag = self
            .receipts
            .tree
            .at(self.position)
            .ok_or(ExportAccountingError::ConflictingTagTrace)?;
        self.row(node, tag.path_view().to_string())
            .map_err(Into::into)
    }

    fn node(&self) -> Result<&NodeInputs, ExportAccountingError> {
        self.receipts
            .get(self.position)
            .ok_or(ExportAccountingError::ConflictingTagTrace)
    }

    fn row<'receipt>(
        &'receipt self,
        node: &'receipt NodeInputs,
        text: String,
    ) -> Result<TagPathRow<'receipt>, ExportAccountingError> {
        let uses = &self.receipts.uses;
        let construction = self.receipts.lineage(self.position, PathUse::Construction);
        let path = uses.value(
            SourceValue::Present(text),
            &construction,
            node.path_complete,
        );
        drop(construction);
        let mut selection = self.receipts.lineage(self.position, PathUse::Topology);
        let depth = uses.value(SourceValue::Present(node.depth), &selection, true);
        let listed = depth.clone().map(|_| node.listed);
        let parent = match &node.parent {
            Some(parent) => {
                selection.push(parent.payload.clone());
                let parent_node = self
                    .receipts
                    .get(parent.position as usize)
                    .ok_or(ExportAccountingError::ConflictingTagTrace)?;
                TagPathParent::Tag {
                    guid: &parent_node.guid_cell,
                    record_index: &parent_node.record_index_cell,
                }
            }
            None => TagPathParent::Root,
        };
        Ok(TagPathRow::new(
            &node.guid_cell,
            &node.record_index_cell,
            path,
            depth,
            listed,
            uses.value(SourceValue::Present(parent), &selection, true),
        ))
    }
}

impl Debug for TagPath {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TagPath")
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

impl Serialize for TagPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        self.fields()
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

impl JsonSchema for TagPath {
    fn inline_schema() -> bool {
        TagPathRow::inline_schema()
    }

    fn schema_name() -> Cow<'static, str> {
        TagPathRow::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        Cow::Borrowed(concat!(module_path!(), "::TagPath"))
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        TagPathRow::json_schema(generator)
    }
}

/// The selected parent of a first-depth-first convenience path.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[schemars(transform = every_field_required)]
pub(super) enum TagPathParent<'receipt> {
    Root,
    Tag {
        guid: &'receipt SourcedValue<CatalogGuid>,
        record_index: &'receipt SourcedValue<u32>,
    },
}

/// One first-selected convenience path with cycles cut. Authored edges remain authoritative.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "TagPath", transform = every_field_required)]
pub struct TagPathRow<'receipt> {
    guid: &'receipt SourcedValue<CatalogGuid>,
    record_index: &'receipt SourcedValue<u32>,
    path: SourcedValue<String>,
    depth: SourcedValue<u32>,
    listed: SourcedValue<bool>,
    parent: SourcedValue<TagPathParent<'receipt>>,
}

/// The original physical Tag header referenced by a selected child path.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct TagPathParentHeader<'receipt> {
    /// The parent's original GUID.
    pub guid: &'receipt SourcedValue<CatalogGuid>,
    /// The parent's exact physical Record index.
    pub record_index: &'receipt SourcedValue<u32>,
}

impl<'receipt> TagPathRow<'receipt> {
    pub(super) const fn new(
        guid: &'receipt SourcedValue<CatalogGuid>,
        record_index: &'receipt SourcedValue<u32>,
        path: SourcedValue<String>,
        depth: SourcedValue<u32>,
        listed: SourcedValue<bool>,
        parent: SourcedValue<TagPathParent<'receipt>>,
    ) -> Self {
        Self {
            guid,
            record_index,
            path,
            depth,
            listed,
            parent,
        }
    }

    /// Returns the GUID of the first selected original Tag.
    #[must_use]
    pub const fn guid(&self) -> &SourcedValue<CatalogGuid> {
        self.guid
    }

    /// Returns the current path's physical Tag Record index.
    #[must_use]
    pub const fn record_index(&self) -> &SourcedValue<u32> {
        self.record_index
    }

    /// Returns the constructed path.
    #[must_use]
    pub const fn path(&self) -> &SourcedValue<String> {
        &self.path
    }

    /// Returns the zero-based depth from the selected root.
    #[must_use]
    pub const fn depth(&self) -> &SourcedValue<u32> {
        &self.depth
    }

    /// Returns whether the selected lineage starts in a `TagDatabase` root array.
    #[must_use]
    pub const fn listed(&self) -> &SourcedValue<bool> {
        &self.listed
    }

    /// Returns the selected parent header, or none for a root.
    #[must_use]
    pub fn parent_header(&self) -> Option<TagPathParentHeader<'receipt>> {
        match self.parent.value()? {
            TagPathParent::Root => None,
            TagPathParent::Tag { guid, record_index } => {
                Some(TagPathParentHeader { guid, record_index })
            }
        }
    }

    /// Returns the origin of the selected root or parent.
    #[must_use]
    pub const fn parent_origin(&self) -> &FieldOrigin {
        self.parent.origin()
    }
}
