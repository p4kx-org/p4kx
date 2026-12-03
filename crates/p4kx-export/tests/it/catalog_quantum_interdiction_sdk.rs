// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::canonical_header::json::assert_canonical;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use p4kx_export::catalog_queries::equipment::ship_systems::{
    QuantumInterdictionGeneratorSnapshot, with_quantum_interdiction_generators_from,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceNumber,
};
use p4kx_extraction::DataForgeEntry;
use serde_json::Value;

use super::{CatalogError, DcbOrigin, ROWS, TestResult, common, fixture, proof};

#[test]
fn quantum_interdiction_sdk_matches_the_marker_graph_and_original_jammer() -> TestResult {
    for (origin, encrypted) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&fixture::database(false), origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalogs = FixtureCatalogs::build(&archive, &entry, common::options())?;
        catalogs.assert_row_sources(&format!("{ROWS}/0"))?;
        catalogs.assert_payload(&format!("{ROWS}/0/jammerSettings/value/jammerRange"))?;

        let [expected] = proof::rows(&catalogs.markers, ROWS)? else {
            return Err("one canonical interdiction generator is expected".into());
        };
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
            .with_quantum_interdiction_generators(
                CatalogRecordSelection::All,
                None,
                |snapshot| verify(&snapshot, expected, encrypted),
            )??;
        let session = CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        session.with_quantum_interdiction_generators(
            CatalogRecordSelection::RecordIndex(0),
            None,
            |snapshot| verify(&snapshot, expected, encrypted),
        )??;
        session.with_quantum_interdiction_generators(
            CatalogRecordSelection::RecordIndex(1),
            None,
            |snapshot| {
                assert_marker_inventory(snapshot.source_inventory());
                assert!(
                    snapshot.rows().is_empty(),
                    "a tag Record is not a device owner"
                );
            },
        )?;
    }
    Ok(())
}

#[test]
fn quantum_interdiction_sdk_rejects_a_foreign_dataforge_origin() -> TestResult {
    let fixture = fixture::database(false);
    let (_local_folder, archive) = common::open(&fixture, DcbOrigin::Plain)?;
    let (_foreign_folder, foreign) = common::open(&fixture, DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&foreign)?;
    let called = std::cell::Cell::new(false);
    let result = with_quantum_interdiction_generators_from(
        &archive,
        &entry,
        CatalogRecordSelection::All,
        None,
        |_| called.set(true),
    );
    assert!(
        matches!(result, Err(CatalogError::SourceOriginMismatch)),
        "identical bytes in another Archive cannot act as the original source"
    );
    assert!(!called.get(), "a rejected source produces no rows");
    Ok(())
}

fn verify(
    snapshot: &QuantumInterdictionGeneratorSnapshot<'_>,
    expected: &Value,
    encrypted: bool,
) -> TestResult {
    let [row] = snapshot.rows() else {
        return Err("expected one original interdiction generator".into());
    };
    assert_eq!(
        row.owner().record_index().value(),
        Some(&0),
        "the SDK preserves the physical Item owner"
    );
    assert!(
        snapshot.coverage().incomplete_fields.is_empty(),
        "the original authored graph is fully available"
    );
    let jammer = row.jammer_settings().value().ok_or("original jammer")?;
    assert!(
        matches!(jammer.jammer_range().value(), Some(ResourceNumber::Single(value)) if value.raw_bits() == 28.0_f32.to_bits()),
        "the original range is available as a stored Single"
    );
    assert_eq!(
        jammer.jammer_range().origin().contains_encrypted_source(),
        Some(encrypted),
        "the jammer range keeps its own source marker"
    );
    let graph = row.visual_graph().value().ok_or("original visual graph")?;
    let states = graph.states().value().ok_or("ordered visual states")?;
    let state = states
        .first()
        .and_then(|slot| slot.value())
        .ok_or("first authored visual state")?;
    assert_eq!(
        state.transitions().value().map(Vec::len),
        Some(2),
        "the graph exposes each authored transition"
    );
    assert_marker_inventory(snapshot.source_inventory());
    assert_canonical(
        row,
        expected,
        "the interdiction graph and its complete set of markers",
    )?;

    Ok(())
}
