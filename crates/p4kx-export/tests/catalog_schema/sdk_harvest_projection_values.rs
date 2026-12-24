// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};

use super::{FAMILY, LATER, OFF_PATH, TestResult};
use crate::sdk_marker_values;

pub(super) fn compare(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    for index in [LATER, OFF_PATH] {
        let selection = CatalogRecordSelection::RecordIndex(index);
        parsed.with_loot_definitions(FAMILY, selection, None, |checked| -> TestResult {
            parsed.values_only().with_loot_definitions(
                FAMILY,
                selection,
                None,
                |values| -> TestResult {
                    assert_eq!(
                        values.harvest_dependency_warning, checked.harvest_dependency_warning,
                        "same reached preset failures"
                    );
                    sdk_marker_values::check(&checked.rows, &values.rows)?;
                    let mut expected = checked.sub_harvestable_multi_configs;
                    for row in &mut expected {
                        row.field_origins = p4kx_extraction::FieldOrigins::new();
                    }
                    let configs: Vec<_> = values
                        .sub_harvestable_multi_configs
                        .iter()
                        .map(|row| &row.value)
                        .collect();
                    assert_eq!(
                        serde_json::to_value(configs)?,
                        serde_json::to_value(expected)?,
                        "same slot values without the optional origin map"
                    );
                    Ok(())
                },
            )?
        })??;
    }
    Ok(())
}
