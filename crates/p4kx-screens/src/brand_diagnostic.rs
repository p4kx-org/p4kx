// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use p4kx_dataforge::Guid;
use serde::{Serialize, Serializer};

/// Original location of a failed reference in a canvas brand group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum BrandStyleField {
    /// The group could not be read or did not declare an identifier field.
    Slot,
    /// The style identifying the brand.
    BrandIdentifier,
    /// The optional style shared by the group.
    SharedStyles,
}

/// Why a referenced brand style could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BrandStyleState {
    /// No target was supplied for a required field, or the target Record is absent.
    Missing,
    /// The group, reference or target could not be read as a style.
    Unreadable,
    /// More than one physical Record has the target GUID.
    Ambiguous,
}

/// How a failed reference relates to the requested brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BrandStyleSelection {
    /// The failed reference belongs to the selected slot.
    Selected,
    /// The failed reference belongs to a different slot.
    Unselected,
    /// The requested code has no match and the slot's identity is unknown.
    Indeterminate,
}

/// A failed reference in an entered canvas, once per original slot and field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct BrandStyleDiagnostic {
    /// Physical DataForge Record index of the canvas.
    pub record_index: u32,
    /// GUID of that canvas.
    #[serde(serialize_with = "guid")]
    pub canvas_guid: Guid,
    /// Zero-based position in the original `brandStyles` array.
    pub slot: usize,
    /// Original field or the slot itself.
    pub field: BrandStyleField,
    /// Authored target, when recoverable even for a dangling reference.
    #[serde(serialize_with = "optional_guid")]
    pub target_guid: Option<Guid>,
    /// Failure when resolving the reference.
    pub state: BrandStyleState,
    /// Effect on the requested render.
    pub selection: BrandStyleSelection,
}

impl BrandStyleDiagnostic {
    /// Returns the original DataForge field path within the canvas.
    #[must_use]
    pub fn field_path(&self) -> String {
        let suffix = match self.field {
            BrandStyleField::Slot => "",
            BrandStyleField::BrandIdentifier => ".brandIdentifier",
            BrandStyleField::SharedStyles => ".sharedStyles",
        };
        format!("brandStyles[{}]{suffix}", self.slot)
    }
}

impl fmt::Display for BrandStyleDiagnostic {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "canvas {} (Record {}), {}",
            self.canvas_guid,
            self.record_index,
            self.field_path()
        )?;
        if let Some(target) = self.target_guid {
            write!(out, " -> {target}")?;
        }
        write!(out, " ({:?}, {:?})", self.state, self.selection)
    }
}

fn guid<S: Serializer>(value: &Guid, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

#[expect(clippy::ref_option, reason = "serde passes the field by reference")]
fn optional_guid<S: Serializer>(value: &Option<Guid>, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serializer.collect_str(value),
        None => serializer.serialize_none(),
    }
}
