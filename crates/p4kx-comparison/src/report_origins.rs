// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::collections::BTreeMap;

use p4kx_extraction::{
    EntryDirectoryOriginsError, FieldOrigin, FieldOrigins, FieldOriginsError, FieldPath,
    FieldPathError, ProvenanceMode, SourceEvidenceError, SourceInventory, SourceUses,
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::ser::Error as _;
use serde::{Serialize, Serializer};
use thiserror::Error;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = historical_optional)]
pub(crate) struct ReportOriginFields {
    #[schemars(schema_with = "profiled_field_origins")]
    pub(crate) field_origins: FieldOrigins,
    #[serde(skip_serializing_if = "is_marker_inventory")]
    pub(crate) provenance: SourceInventory,
}

impl ReportOriginFields {
    pub(crate) fn finish(
        fields: FieldOrigins,
        uses: &SourceUses,
    ) -> Result<Self, ReportOriginsError> {
        Ok(Self {
            field_origins: fields,
            provenance: uses.freeze()?,
        })
    }
}

pub(crate) fn is_marker_inventory(inventory: &SourceInventory) -> bool {
    inventory.provenance_mode() == ProvenanceMode::MarkersOnly
}

#[expect(
    clippy::zero_sized_map_values,
    reason = "the map type supplies a JSON Schema and never stores values"
)]
fn profiled_field_origins(generator: &mut SchemaGenerator) -> Schema {
    let full = generator.subschema_for::<FieldOrigins>();
    let markers = generator.subschema_for::<BTreeMap<FieldPath, ComparisonEncryptionMarker>>();
    schemars::json_schema!({"anyOf": [full, markers]})
}

struct ComparisonEncryptionMarker;

impl JsonSchema for ComparisonEncryptionMarker {
    fn schema_name() -> Cow<'static, str> {
        "ComparisonEncryptionMarker".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "type": "object",
            "properties": {"containsEncryptedSource": {"type": ["boolean", "null"]}},
            "required": ["containsEncryptedSource"],
            "additionalProperties": false
        })
    }
}

fn historical_optional(schema: &mut Schema) {
    if let Some(properties) = schema.as_object_mut() {
        properties.remove("required");
    }
}

#[derive(Debug, Error)]
pub(crate) enum ReportOriginsError {
    #[error(transparent)]
    Entry(#[from] EntryDirectoryOriginsError),
    #[error(transparent)]
    Source(#[from] SourceEvidenceError),
    #[error(transparent)]
    Path(#[from] FieldPathError),
    #[error(transparent)]
    Duplicate(#[from] FieldOriginsError),
}

#[derive(Debug)]
pub(crate) struct ReportOrigins(pub(crate) Result<ReportOriginFields, ReportOriginsError>);

impl Serialize for ReportOrigins {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0
            .as_ref()
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

pub(crate) fn put(
    fields: &mut FieldOrigins,
    path: &str,
    origin: FieldOrigin,
) -> Result<(), ReportOriginsError> {
    Ok(fields.insert(FieldPath::parse(path)?, origin)?)
}
