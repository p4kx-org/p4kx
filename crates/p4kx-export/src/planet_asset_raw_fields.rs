// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, SourceUseRole, SourceValue, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::catalog_read::entry_json_object::{self, EntryJsonObject};
use crate::catalog_read::parsed_entry_json::SourceNode;
use crate::schema_fields::every_field_required;

/// An original unprojected JSON member with its own source evidence.
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct RawPlanetAssetMember {
    #[schemars(extend("x-gameText" = true))]
    /// The exact authored member name token.
    pub name: SourcedValue<String>,
    #[schemars(extend("x-gameText" = true))]
    /// The exact authored value token.
    pub token: SourcedValue<String>,
}

pub(crate) fn collect(
    o: &EntryJsonObject<'_, '_>,
) -> Result<Vec<RawPlanetAssetMember>, CatalogError> {
    o.additional_fields(|name, node, sources| {
        let name_source = (sources.evidence_mode() == EvidenceMode::Checked)
            .then(|| name.observe(SourceUseRole::Payload))
            .transpose()?;
        let token = entry_json_object::payload_value(node, sources, token(node))?;
        Ok(RawPlanetAssetMember {
            name: sources.value(
                SourceValue::Present(name.raw().to_owned()),
                name_source.as_slice(),
                true,
            ),
            token,
        })
    })
}

pub(crate) fn token(node: &SourceNode<'_>) -> SourceValue<String> {
    SourceValue::Present(node.token.raw().to_owned())
}
