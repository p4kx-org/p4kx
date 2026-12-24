// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceValue, SourcedValue, Value};

use crate::CatalogError;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact};
use crate::catalog_v3::cargo_source;

pub(crate) fn mining_flag(
    fields: &OriginalFlowFields<'_, '_, '_>,
) -> Result<SourcedValue<bool>, CatalogError> {
    let mut selection = fields.component_selection(None)?;
    let mut state = SourceValue::Unreadable;
    if let Some(Value::Array(components)) = fields.root().field("Components") {
        let grid = cargo_source::GridComponents::read(components);
        if grid.unique_storage().is_none() {
            state = SourceValue::Invalid;
        } else if let Some(explicit) = grid.explicit {
            let field = fields.observe_field_selection(
                fields.fact(explicit)?,
                "miningOnly",
                &mut |used| {
                    selection.uses.push(used);
                    Ok(())
                },
            )?;
            if let Some(Value::Bool(value)) = field.map(OriginalValueFact::value) {
                state = SourceValue::Present(*value);
            }
        } else {
            state = SourceValue::Absent;
        }
    }
    if !selection.complete {
        state = SourceValue::Unreadable;
    }
    Ok(fields
        .sources()
        .value(state, &selection.uses, selection.complete))
}
