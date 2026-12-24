// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogOptions, CatalogPublicationMode, build_catalog_from};
use p4kx_extraction::{Archive, DataForgeEntry, FieldOrigin, SourceValueState};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::super::{CONTRACT_SCENARIO_REQUIREMENTS, LOCAL_CONTRACT_GENERATORS};
use super::{Route, TestResult};

#[path = "sdk_generator_facet_fixture.rs"]
mod fixture;
#[path = "sdk_generator_facet_values.rs"]
mod values;

pub(super) fn read() -> TestResult<[Route; 2]> {
    let (_folder, archive) = fixture::open(fixture::Input::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_contract_generator_facets(CatalogRecordSelection::All, None, |snapshot| {
        assert_marker_inventory(&snapshot.source_inventory);
        for (position, row) in snapshot.local_generators.iter().enumerate() {
            let scope = row.scope().ok_or("authored local scope")?;
            let path = format!(
                "{LOCAL_CONTRACT_GENERATORS}/rows/{position}/localGeneratorParams/value/scope"
            );
            assert_origin(scope.origin(), &catalog, &path)?;
        }
        for (position, row) in snapshot.scenario_requirements.iter().enumerate() {
            let slots = row.scenarios().value().ok_or("authored scenario list")?;
            let [target, null] = slots.as_slice() else {
                return Err("both original scenario slots".into());
            };
            let path =
                format!("{CONTRACT_SCENARIO_REQUIREMENTS}/rows/{position}/scenarios/value/0");
            assert_origin(target.origin(), &catalog, &path)?;
            assert_eq!(
                null.state(),
                SourceValueState::Null,
                "the authored null keeps its position"
            );
        }
        Ok([
            witness(
                LOCAL_CONTRACT_GENERATORS,
                snapshot.local_generator_availability,
                &snapshot.local_generators,
                &catalog,
            )?,
            witness(
                CONTRACT_SCENARIO_REQUIREMENTS,
                snapshot.scenario_requirement_availability,
                &snapshot.scenario_requirements,
                &catalog,
            )?,
        ])
    })?
}

fn assert_origin(origin: &FieldOrigin, catalog: &FixtureCatalogs, path: &str) -> TestResult {
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "the exact fixture datum came from the encrypted DataForge Entry"
    );
    assert!(
        origin.source_set_complete() && origin.source_uses_refs().is_empty(),
        "the public field keeps its encryption marker"
    );
    catalog.assert_payload(path)
}

fn witness<Row: JsonSchema + Serialize>(
    dataset: &'static str,
    availability: DatasetAvailability,
    rows: &[Row],
    catalog: &FixtureCatalogs,
) -> TestResult<Route> {
    let expected = catalog
        .markers
        .pointer(dataset)
        .ok_or("canonical Generator facet table")?;
    let table = json!({"availability": availability, "rows": rows});
    assert_eq!(
        &table, expected,
        "the canonical table and source references at {dataset}"
    );
    Route::queried_rows(dataset, rows, None)
}

#[test]
fn generator_facets_stay_within_selected_owner_and_reuse_its_arena_references() -> TestResult<()> {
    let (_folder, archive) = fixture::open(fixture::Input::LockedLocale)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::RecordIndex(fixture::PRIMARY_INDEX);
    parsed.with_contract_generator_facets(selection, None, |snapshot| -> TestResult<()> {
        let ([local], [scenario]) = (
            snapshot.local_generators.as_slice(),
            snapshot.scenario_requirements.as_slice(),
        ) else {
            return Err("only the selected Generator supplies both authored facets".into());
        };
        assert_eq!(
            local.record_index(),
            fixture::PRIMARY_INDEX,
            "selected physical Handler owner"
        );
        assert_eq!(
            scenario.record_index(),
            fixture::PRIMARY_INDEX,
            "selected physical scenario-list owner"
        );
        assert_eq!(
            local.scope().and_then(|scope| scope.value()),
            Some(&"FixturePlanet"),
            "the unselected Generator does not provide source data"
        );
        parsed.with_contract_generators(selection, None, |definitions| -> TestResult<()> {
            let [owner] = definitions.rows.as_slice() else {
                return Err("one independent raw Generator arena".into());
            };
            assert_eq!(
                owner.input_ref(),
                local.input_ref(),
                "the Handler has the same physical input"
            );
            assert_eq!(
                owner.input_ref(),
                scenario.input_ref(),
                "the scenario list has the same physical input"
            );
            let arena = owner.source();
            assert!(
                arena.value(local.handler()).is_some()
                    && arena.value(scenario.scenarios_value()).is_some(),
                "the selective facet references resolve in the original Generator arena"
            );
            Ok(())
        })?
    })?
}

#[test]
fn generator_facets_keep_dangling_references_and_flag_decoder_errors() -> TestResult<()> {
    let (_folder, archive) = fixture::open(fixture::Input::MalformedCoverage)?;
    let entry = DataForgeEntry::read(&archive)?;
    let normal = CatalogOptions::new(UNIX_EPOCH);
    let diagnostic = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..normal
    };
    let catalog = FixtureCatalogs::build(&archive, &entry, diagnostic)?;
    check_error_facet_wire(&archive, &entry, &catalog, &[fixture::OTHER_INDEX])?;
    assert_eq!(
        catalog
            .markers
            .pointer("/exportHealth/status")
            .and_then(Value::as_str),
        Some("incomplete"),
        "the invalid Bool still blocks canonical publication"
    );
    check_diagnostic(
        &catalog.markers,
        "unreadableSource",
        "error",
        fixture::OTHER_INDEX,
    )?;
    assert!(
        matches!(
            build_catalog_from(&archive, &entry, normal.with_full_provenance()),
            Err(CatalogError::IncompleteExport(_))
        ),
        "Normal publication must still refuse malformed original data"
    );

    let (_folder, archive) = fixture::open(fixture::Input::DanglingScenario)?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, normal)?;
    check_error_facet_wire(&archive, &entry, &catalog, &[])?;
    assert_eq!(
        catalog
            .markers
            .pointer("/exportHealth/status")
            .and_then(Value::as_str),
        Some("complete"),
        "the preserved dangling reference is valid Normal output"
    );
    check_diagnostic(
        &catalog.markers,
        "danglingReference",
        "information",
        fixture::PRIMARY_INDEX,
    )
}

fn check_error_facet_wire(
    archive: &Archive,
    entry: &DataForgeEntry,
    catalog: &FixtureCatalogs,
    incomplete: &[u32],
) -> TestResult<()> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_contract_generator_facets(CatalogRecordSelection::All, None, |snapshot| {
        assert_marker_inventory(&snapshot.source_inventory);
        assert_eq!(
            snapshot.coverage.incomplete_fields, incomplete,
            "only actual decoder failures make the selected facet scope incomplete"
        );
        assert!(
            snapshot.coverage.unreadable_headers.is_empty()
                && snapshot.coverage.unreadable_bodies.is_empty(),
            "the valid physical Generator records remain readable"
        );
        witness(
            LOCAL_CONTRACT_GENERATORS,
            snapshot.local_generator_availability,
            &snapshot.local_generators,
            catalog,
        )?;
        witness(
            CONTRACT_SCENARIO_REQUIREMENTS,
            snapshot.scenario_requirement_availability,
            &snapshot.scenario_requirements,
            catalog,
        )?;
        let requirement = snapshot
            .scenario_requirements
            .first()
            .filter(|row| row.record_index() == fixture::PRIMARY_INDEX)
            .ok_or("physical owner with the dangling link")?;
        let slots = requirement
            .scenarios()
            .value()
            .ok_or("authored scenarios")?;
        let [link, null] = slots.as_slice() else {
            return Err("both source scenario slots".into());
        };
        let target = link.value().ok_or("original dangling reference")?;
        assert!(
            target.guid().value().is_some() && target.resolved_index().is_none(),
            "the unresolved link retains its GUID without a fabricated target"
        );
        assert_eq!(
            null.state(),
            SourceValueState::Null,
            "the null slot is retained"
        );
        let path = format!("{CONTRACT_SCENARIO_REQUIREMENTS}/rows/0/scenarios/value/0/value/guid");
        assert_origin(target.guid().origin(), catalog, &path)
    })?
}

fn check_diagnostic(catalog: &Value, code: &str, severity: &str, record: u32) -> TestResult<()> {
    let diagnostics = catalog
        .pointer("/exportHealth/diagnostics")
        .and_then(Value::as_array)
        .ok_or("canonical diagnostic rows")?;
    let found = diagnostics.iter().any(|diagnostic| {
        diagnostic.get("code").and_then(Value::as_str) == Some(code)
            && diagnostic.get("severity").and_then(Value::as_str) == Some(severity)
            && diagnostic
                .get("examples")
                .and_then(Value::as_array)
                .is_some_and(|examples| {
                    examples.iter().any(|example| {
                        example
                            .pointer("/recordIndex/value")
                            .and_then(Value::as_u64)
                            == Some(u64::from(record))
                    })
                })
    });
    assert!(
        found,
        "canonical {severity} {code} at physical Record {record}"
    );
    Ok(())
}
