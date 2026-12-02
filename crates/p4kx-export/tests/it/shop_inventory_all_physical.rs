// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::shops::visit_shops;
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_extraction::Archive;
use serde_json::{Value, json};

use super::TestResult;
use crate::catalog_shop_inventory_resolution::marker_projection::project_full_value;

pub(super) fn assert_scope(archive: &Archive, catalog: &Value) -> TestResult {
    let mut rows = Vec::new();
    let all =
        visit_shops::<CatalogError>(archive, StarmapTraversalBudget::default(), None, |shop| {
            rows.push(serde_json::to_value(shop).map_err(CatalogError::Json)?);
            Ok(())
        })?;
    assert_eq!(
        all.coverage.inventory_payloads, 1,
        "compatibility opens only the last physical file"
    );
    let mut expected = catalog["shops"].clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        json!(rows),
        expected,
        "duplicate inventory preserves the Normal array"
    );
    assert_eq!(
        (
            all.source_inventory.use_count(),
            all.source_inventory.source_count()
        ),
        (0, 0),
        "the visitor retains no physical evidence for duplicate inventory inputs"
    );
    Ok(())
}
