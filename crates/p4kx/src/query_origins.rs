// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigins, ProvenanceMode, SourceInventory, SourceUses};
use serde::Serialize;

/// Per-field markers and the optional detailed inventory for a JSON query result.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QueryOrigins {
    field_origins: FieldOrigins,
    #[serde(skip_serializing_if = "Option::is_none")]
    provenance: Option<SourceInventory>,
}

impl QueryOrigins {
    pub(crate) fn source_uses(mode: ProvenanceMode) -> SourceUses {
        if mode == ProvenanceMode::Full {
            SourceUses::new()
        } else {
            SourceUses::with_provenance_mode(mode)
        }
    }

    pub(crate) fn from_inventory(field_origins: FieldOrigins, inventory: SourceInventory) -> Self {
        let provenance = (inventory.provenance_mode() == ProvenanceMode::Full).then_some(inventory);
        Self {
            field_origins,
            provenance,
        }
    }
}
