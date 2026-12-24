// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Authored declarations for a physical `BuildingBlocks` canvas or shared style.

use std::collections::BTreeMap;
use std::io;

use p4kx_dataforge::{
    DataForge, DataForgeError, Guid, JsonLayout, Record, RecordJson, RecordJsonStep, TreeBuilder,
};
use serde::Serialize;
use serde_json::Value as Json;
use thiserror::Error;

use super::record_subtree_origins::{Capture, bound_source, header_location};
use crate::{
    DataForgeEntry, DataForgeOrigin, FieldOrigins, FieldPath, InputScope, ProvenanceMode,
    SourceInventory, SourceScope, SourceUseRole, SourceUses,
};

#[path = "binding_values.rs"]
mod values;

pub use values::BindingValues;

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

/// Canvas declaration selection.
#[derive(Debug)]
#[non_exhaustive]
pub struct CanvasFields;
/// Shared style declaration selection.
#[derive(Debug)]
#[non_exhaustive]
pub struct StyleFields;
/// Authored canvas inputs with the original scene and operation indices.
pub type CanvasBindings = BindingDeclarations<CanvasFields>;
/// Shared style rules and original values in Record JSON form.
pub type StyleBindings = BindingDeclarations<StyleFields>;
/// Declarations and field origins from one physical presentation Record.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BindingDeclarations<Kind> {
    #[serde(skip)]
    kind: std::marker::PhantomData<Kind>,
    /// Physical Record position within this DataForge.
    pub record_index: u32,
    /// Record identity for joining incoming references.
    #[serde(serialize_with = "serialize_guid")]
    pub guid: Guid,
    /// Authored Record path.
    pub record_path: String,
    /// Selected canonical Record JSON fields. Missing keys were undeclared.
    pub declarations: BTreeMap<String, Json>,
    /// Origins of the three Record header values, addressed from the result root.
    pub header_origins: FieldOrigins,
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

/// A presentation Record could not be read from its original input.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CanvasBindingsError {
    /// The input or the physical canvas owner could not be established.
    #[error("expected a BuildingBlocks canvas at this position in the supplied DataForge entry")]
    Identity,
    /// The selector did not identify one physical shared style in the supplied input.
    #[error("expected one BuildingBlocks shared style in the supplied DataForge entry")]
    StyleIdentity,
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
        Self::capture(entry, forge, record_index, mode, Selection::Canvas)
    }
}

impl StyleBindings {
    /// Reads all declarations of one shared style with field markers.
    ///
    /// # Errors
    /// Returns an error for mismatched inputs, a different Record type or unreadable fields.
    pub fn read(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
    ) -> Result<Self, CanvasBindingsError> {
        Self::read_with_provenance_mode(entry, forge, record_index, ProvenanceMode::MarkersOnly)
    }

    /// Reads shared rules, conditions and modifiers without applying a theme.
    ///
    /// # Errors
    /// Returns an error when the Record or its sources cannot be read.
    pub fn read_with_provenance_mode(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
        mode: ProvenanceMode,
    ) -> Result<Self, CanvasBindingsError> {
        Self::capture(entry, forge, record_index, mode, Selection::Style)
    }
}

const STYLE: &str = "BuildingBlocks_Style";

/// Resolves a shared style by physical index, GUID or exact Record path.
///
/// # Errors
/// Rejects missing, ambiguous, unreadable and wrong-type selections.
pub fn style_record_index(
    forge: &DataForge<'_>,
    selector: &str,
) -> Result<u32, CanvasBindingsError> {
    let text = selector.trim();
    let invalid = || CanvasBindingsError::StyleIdentity;
    let record = if let Ok(index) = text.parse::<u32>() {
        forge.record(index).ok_or_else(invalid)?
    } else if let Ok(guid) = text.parse::<Guid>() {
        let mut matches = forge.records_by_guid(guid);
        let first = matches.next().ok_or_else(invalid)?;
        if matches.next().is_some() {
            return Err(invalid());
        }
        first
    } else {
        let mut selected = None;
        for record in forge.records_at_path(text) {
            if record.type_name()? == STYLE && selected.replace(record).is_some() {
                return Err(invalid());
            }
        }
        selected.ok_or_else(invalid)?
    };
    if record.type_name()? != STYLE {
        return Err(invalid());
    }
    Ok(record.index())
}

#[derive(Clone, Copy)]
enum Selection {
    Canvas,
    Style,
}

impl Selection {
    fn includes(self, name: &str) -> bool {
        match self {
            Self::Canvas => DECLARATIONS.contains(&name),
            Self::Style => true,
        }
    }

    fn record<'a, 'f>(
        self,
        entry: &'a DataForgeEntry,
        forge: &'f DataForge<'_>,
        index: u32,
    ) -> Result<(&'a DataForgeOrigin, Record<'f>), CanvasBindingsError> {
        let invalid = || match self {
            Self::Canvas => CanvasBindingsError::Identity,
            Self::Style => CanvasBindingsError::StyleIdentity,
        };
        let expected = match self {
            Self::Canvas => CANVAS,
            Self::Style => STYLE,
        };
        let origin = entry.origin_of(forge).ok_or_else(invalid)?;
        let record = forge.record(index).ok_or_else(invalid)?;
        if record.type_name()? != expected {
            return Err(invalid());
        }
        Ok((origin, record))
    }
}

impl<Kind> BindingDeclarations<Kind> {
    fn capture(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
        mode: ProvenanceMode,
        selection: Selection,
    ) -> Result<Self, CanvasBindingsError> {
        let (origin, record) = selection.record(entry, forge, record_index)?;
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
            if !selection.includes(name) {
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
            kind: std::marker::PhantomData,
            record_index,
            guid: record.guid(),
            record_path: record.record_path()?.to_owned(),
            declarations,
            header_origins: header_origins(&uses, &scope, complete, record_index)?,
            field_origins: capture.fields,
            provenance: uses.freeze()?,
        })
    }
}

fn header_origins(
    uses: &SourceUses,
    scope: &SourceScope,
    complete: bool,
    index: u32,
) -> Result<FieldOrigins, CanvasBindingsError> {
    let mut fields = FieldOrigins::new();
    for (path, field, role) in [
        ("/recordIndex", "recordIndex", SourceUseRole::Selector),
        ("/guid", "guid", SourceUseRole::Payload),
        ("/recordPath", "fileName", SourceUseRole::Conversion),
    ] {
        let source = scope.at(header_location(index, field), role)?;
        fields
            .insert(FieldPath::parse(path)?, uses.origin(&[source], complete))
            .map_err(io::Error::other)?;
    }
    Ok(fields)
}
