// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selected authored declarations for one physical `BuildingBlocks` canvas.

use std::collections::BTreeMap;
use std::io;

use p4kx_dataforge::{
    DataForge, DataForgeError, Guid, JsonLayout, RecordJson, RecordJsonStep, TreeBuilder,
};
use serde::Serialize;
use serde_json::Value as Json;
use thiserror::Error;

use super::record_subtree_origins::{Capture, bound_source};
use crate::{
    DataForgeEntry, FieldOrigins, FieldPath, InputScope, ProvenanceMode, SourceInventory,
    SourceUses,
};

const CANVAS: &str = "BuildingBlocks_Canvas";
const DECLARATIONS: &[&str] = &[
    "coordinateMethod",
    "size",
    "scene",
    "library",
    "operations",
    "staticVariables",
    "defaultStyles",
    "embeddedStyles",
    "style",
    "brandStyles",
];

/// Authored bindings and presentation inputs, with the original scene and operation indices.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CanvasBindings {
    /// Physical Record position within this DataForge.
    pub record_index: u32,
    /// Canvas identity for joining incoming references.
    #[serde(serialize_with = "serialize_guid")]
    pub guid: Guid,
    /// Authored Record path.
    pub record_path: String,
    /// Selected canonical Record JSON fields. Missing keys were undeclared.
    pub declarations: BTreeMap<String, Json>,
    /// Origins relative to the declarations object.
    pub field_origins: FieldOrigins,
    /// Shared sources for full provenance.
    #[serde(skip_serializing_if = "markers_only")]
    pub provenance: SourceInventory,
}

fn serialize_guid<S: serde::Serializer>(guid: &Guid, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(guid)
}

fn markers_only(inventory: &SourceInventory) -> bool {
    inventory.provenance_mode() == ProvenanceMode::MarkersOnly
}

/// A selected canvas could not be read from its original input.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CanvasBindingsError {
    /// The input or the physical canvas owner could not be established.
    #[error("expected a BuildingBlocks canvas at this position in the supplied DataForge entry")]
    Identity,
    /// An original Record or its layout could not be read.
    #[error(transparent)]
    Record(#[from] DataForgeError),
    /// A selected subtree could not be emitted.
    #[error(transparent)]
    Read(#[from] io::Error),
    /// A canonical JSON value could not be read.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A physical source could not be registered.
    #[error(transparent)]
    Evidence(#[from] crate::SourceEvidenceError),
    /// A projected source address could not be represented.
    #[error(transparent)]
    Path(#[from] crate::FieldPathError),
}

impl CanvasBindings {
    /// Borrows all authored operation slots, including null and unreadable values.
    #[must_use]
    pub fn operations(&self) -> Option<&[Json]> {
        self.declarations
            .get("operations")?
            .as_array()
            .map(Vec::as_slice)
    }

    /// Resolves a canonical local operation reference when its owner, slot and declared type match.
    #[must_use]
    pub fn linked_operation(&self, reference: &Json) -> Option<&Json> {
        let guid = reference.get("guid")?.as_str()?.parse::<Guid>().ok()?;
        if guid != self.guid || reference.get("path")?.as_str()? != self.record_path {
            return None;
        }
        let slot = reference
            .get("at")?
            .as_str()?
            .strip_prefix("operations[")?
            .strip_suffix(']')?;
        if (slot.len() > 1 && slot.starts_with('0')) || !slot.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let operation = self.operations()?.get(slot.parse::<usize>().ok()?)?;
        (operation.get("$type")?.as_str()? == reference.get("type")?.as_str()?).then_some(operation)
    }

    /// Reads one physical canvas with field markers.
    ///
    /// # Errors
    /// Returns an error for mismatched inputs, a non-canvas or an unreadable projection.
    pub fn read(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
    ) -> Result<Self, CanvasBindingsError> {
        Self::read_with_provenance_mode(entry, forge, record_index, ProvenanceMode::MarkersOnly)
    }

    /// Reads one canvas without evaluating or filtering its runtime inputs.
    ///
    /// # Errors
    /// Returns an error for mismatched inputs, a non-canvas or an unreadable projection.
    pub fn read_with_provenance_mode(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
        mode: ProvenanceMode,
    ) -> Result<Self, CanvasBindingsError> {
        let origin = entry
            .origin_of(forge)
            .ok_or(CanvasBindingsError::Identity)?;
        let record = forge
            .record(record_index)
            .ok_or(CanvasBindingsError::Identity)?;
        if record.type_name()? != CANVAS {
            return Err(CanvasBindingsError::Identity);
        }
        let positioned = TreeBuilder::new().build_positioned(&record)?;
        let root = positioned.tree().root();
        let uses = SourceUses::with_compact_use_refs_for(mode);
        let (input, complete) = bound_source(origin);
        let scope = uses.observe(input, InputScope::Payload)?;
        let mut capture = Capture::new(&uses, &scope, complete, record_index, root.struct_index())?;
        let mut writer = RecordJson::new(JsonLayout::Compact);
        let mut bytes = Vec::new();
        let mut declarations = BTreeMap::new();
        for (index, field) in root.fields().iter().enumerate() {
            let name = field.name();
            if !DECLARATIONS.contains(&name) {
                continue;
            }
            let mut path = FieldPath::root();
            path.push_field(name)?;
            capture.select(&path);
            bytes.clear();
            writer.write_observed_value(
                &positioned,
                &[RecordJsonStep::Field(index)],
                &mut bytes,
                &mut capture,
            )?;
            declarations.insert(name.to_owned(), serde_json::from_slice(&bytes)?);
        }
        Ok(Self {
            record_index,
            guid: record.guid(),
            record_path: record.record_path()?.to_owned(),
            declarations,
            field_origins: capture.fields,
            provenance: uses.freeze()?,
        })
    }
}
