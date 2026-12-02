// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::error::Error;

use p4kx_export::catalog_queries::{CatalogQuerySession, CatalogRecordSelection, ProvenanceMode};

use super::shared_xml_fixture;
use crate::commodity_v3_fixture::TestResult;
use crate::sdk_full_proof as full_proof;

#[test]
fn all_owner_port_reuse_matches_independent_cold_owner_results() -> TestResult {
    let (_folder, archive) = shared_xml_fixture()?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let session = CatalogQuerySession::open(&archive, full_proof::NO_LANGUAGES, None)?
            .with_provenance_mode(mode);
        let parsed = session.parsed(None)?;
        let mut expected = BTreeMap::new();
        for index in 0..4 {
            let cold = parsed.read_loadouts(CatalogRecordSelection::RecordIndex(index), None)?;
            expected.insert(index, cold);
        }
        let mut seen = Vec::new();
        let summary = parsed.visit_loadouts::<Box<dyn Error>>(
            CatalogRecordSelection::All,
            None,
            |snapshot| {
                let cold = expected
                    .get(&snapshot.record_index)
                    .ok_or("a fixture owner")?;
                assert_eq!(
                    serde_json::to_value(&snapshot.row)?,
                    serde_json::to_value(cold.rows.first())?,
                    "{mode:?} independent owner values and encryption markers"
                );
                assert_eq!(
                    serde_json::to_value(&snapshot.source_inventory)?,
                    serde_json::to_value(&cold.source_inventory)?,
                    "{mode:?} the current owner's source inventory"
                );
                assert_eq!(
                    snapshot.dependencies.alignment, cold.dependencies.alignment,
                    "{mode:?} all independently reached physical roles and states"
                );
                assert!(
                    snapshot.dependencies.is_complete(),
                    "{mode:?} complete sources stay complete after reuse"
                );
                seen.push(snapshot.record_index);
                Ok(())
            },
        )?;
        assert_eq!(seen, [0, 1, 2, 3], "all owners keep canonical order");
        assert_eq!(summary.owner_count, 4, "all admitted physical owners");
        assert_eq!(summary.row_count, 4, "all four fixture owners have ports");
        assert!(
            summary.dependencies_complete,
            "complete terminal dependency coverage"
        );
    }
    Ok(())
}
