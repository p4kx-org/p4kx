// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::crafting::CrafterComponent;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceNumber,
};
use p4kx_extraction::{Archive, EvidenceStatus};
use serde_json::Value;

use crate::commodity_v3_fixture::guid;
use crate::crafters_fixture::{BENCH, write_archive};
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

use super::{TestResult, crafter, options};

#[test]
fn crafting_station_source_fields_and_sdk_rows_match() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        write_archive(directory.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let built = build_catalog(&archive, options(None).with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let bench = crafter(&catalog, BENCH)?;
    proof::with_origins(bench.clone(), &catalog)?;
    proof::closure(&catalog)?;
    let mut expected = bench.clone();
    project_full_value(&mut expected)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selection = CatalogRecordSelection::Guid(guid(BENCH).parse()?);
    session.with_crafters(selection, None, |snapshot| {
        let [station] = snapshot.rows.as_slice() else {
            return Err("one selected original crafter".into());
        };
        assert_eq!(
            serde_json::to_value(station)?,
            expected,
            "the SDK and Catalog agree on values, slots and markers"
        );
        assert_marker_inventory(&snapshot.source_inventory);
        let component = station.component().value().ok_or("original component")?;
        let parsed = session.parsed(None)?;
        parsed
            .values_only()
            .with_crafters(selection, None, |values| {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "no origin or dependency proof"
                );
                crate::sdk_marker_values::check(&snapshot.rows, &values.rows)
            })??;
        verify_component(component)
    })?
}

fn verify_component(component: &CrafterComponent<'_>) -> TestResult {
    assert_eq!(
        component.component_ordinal().value(),
        Some(&1),
        "the original slot follows the unrelated component"
    );
    let limit = component.max_jobs_in_history();
    assert!(
        matches!(limit.value(), Some(ResourceNumber::Int32 { value: 10 })),
        "the original history limit retains its storage"
    );
    assert_eq!(
        limit.origin().contains_encrypted_source(),
        Some(true),
        "the field keeps its encrypted DCB origin"
    );
    let queues = component.queues().value().ok_or("original queue array")?;
    let [first, second] = queues.as_slice() else {
        return Err("two original ordered queues".into());
    };
    assert_eq!(
        (
            first.value().and_then(|queue| queue.name().value()),
            second.value().and_then(|queue| queue.name().value())
        ),
        (Some(&"Fabricator"), Some(&"Workbench")),
        "original queue positions"
    );
    Ok(())
}
