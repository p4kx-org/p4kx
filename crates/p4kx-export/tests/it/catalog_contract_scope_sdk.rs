// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::location_vocabulary::{
    ContractScopeSnapshot, with_contract_scopes,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{DataForgeEntry, SourceValueState};
use serde_json::{Value, json};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as origin;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[path = "catalog_contract_scope_sdk_fixture.rs"]
mod fixture;

const TABLE: &str = "/definitions/contractScopes";

#[test]
fn contract_scope_sdk_matches_all_canonical_slots_and_public_text() -> TestResult {
    let (_folder, archive) = common::open(
        &fixture::database(fixture::Layout::Complete),
        DcbOrigin::Encrypted,
    )?;
    let catalog: Value = serde_json::from_slice(
        build_catalog(&archive, common::options().with_full_provenance())?.json(),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?
    .with_contract_scopes(CatalogRecordSelection::All, None, |snapshot| {
        check_parity(&snapshot, &catalog)
    })??;
    origin::closure(&catalog)
}

fn check_parity(snapshot: &ContractScopeSnapshot<'_>, catalog: &Value) -> TestResult {
    assert_marker_inventory(snapshot.source_inventory());
    let [row] = snapshot.rows() else {
        return Err("one physical contract scope definition".into());
    };
    assert_eq!(
        row.source().record_index().value(),
        Some(&0),
        "the original owner Record"
    );
    let coverage = snapshot.coverage();
    assert!(
        coverage.unreadable_headers.is_empty()
            && coverage.unreadable_bodies.is_empty()
            && coverage.incomplete_fields.is_empty(),
        "the malformed Record of a different family is excluded",
    );
    let choice = row.sector().value().ok_or("authored sector slot")?;
    assert_eq!(
        choice.icon().value(),
        Some(&fixture::ICON),
        "original icon locator"
    );
    assert_eq!(
        choice.icon().origin().contains_encrypted_source(),
        Some(true),
        "per-field source encryption"
    );
    let table = origin::at(catalog, TABLE)?;
    assert_eq!(
        table.get("availability"),
        Some(&serde_json::to_value(snapshot.availability())?),
        "source declaration availability"
    );
    let mut rows = table
        .get("rows")
        .ok_or("canonical scope definitions")?
        .clone();
    project_full_value(&mut rows)?;
    assert_eq!(
        serde_json::to_value(snapshot.rows())?,
        rows,
        "all seven canonical slots and their local markers",
    );
    check_label(
        choice
            .display_name()
            .value()
            .ok_or("public label reference")?,
        snapshot,
        catalog,
    )
}

fn check_label(
    reference: &p4kx_export::catalog_queries::PublicNameRef,
    snapshot: &ContractScopeSnapshot<'_>,
    catalog: &Value,
) -> TestResult {
    let text = snapshot
        .public_name(reference)
        .ok_or("selected public name row")?;
    assert_eq!(
        text.key().value(),
        Some(&fixture::LABEL),
        "the original locale key"
    );
    assert!(
        snapshot.game_texts().is_empty(),
        "scope labels use the public domain"
    );
    let row = serde_json::to_value(text)?;
    assert_eq!(
        origin::at(&row, "/translations/value/de/displayText/value")?,
        "Gemeinsamer Text",
        "available localization of the original label",
    );
    let mut expected = common::text_row(catalog, "publicNames", &json!(reference))?.clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        row, expected,
        "public label and translations retain original values and markers",
    );
    Ok(())
}

#[test]
fn contract_scope_values_keep_texts_and_partial_rows() -> TestResult {
    let full = fixture::database(fixture::Layout::Complete);
    let partial = fixture::database(fixture::Layout::Unreadable);
    for (database, selection) in [
        (&full, CatalogRecordSelection::All),
        (&partial, CatalogRecordSelection::RecordIndex(0)),
    ] {
        let (_dir, archive) = common::open(database, DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
        session.with_localized_queries(None, |parsed| -> TestResult {
            parsed.with_contract_scopes(selection, None, |checked| -> TestResult {
                parsed
                    .values_only()
                    .with_contract_scopes(selection, None, |view| {
                        crate::sdk_equipment_values::check(&checked, &view)
                    })?
            })?
        })?;
    }
    Ok(())
}

#[test]
fn contract_scope_sdk_keeps_readable_slots_when_one_icon_is_unreadable() -> TestResult {
    let (_folder, archive) = common::open(
        &fixture::database(fixture::Layout::Unreadable),
        DcbOrigin::Encrypted,
    )?;
    with_contract_scopes(
        &archive,
        CatalogRecordSelection::RecordIndex(0),
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| -> TestResult {
            assert_eq!(
                snapshot.coverage().incomplete_fields,
                [0],
                "the selected owner contains an unreadable value"
            );
            let [row] = snapshot.rows() else {
                return Err("partial physical scope Record".into());
            };
            let sector = row.sector().value().ok_or("original sector declaration")?;
            assert_eq!(
                sector.icon().state(),
                SourceValueState::Unreadable,
                "failed icon remains distinct from absence"
            );
            let location = row
                .location()
                .value()
                .ok_or("original location declaration")?;
            assert_eq!(
                location.icon().value(),
                Some(&fixture::ICON),
                "independent scope remains available"
            );
            Ok(())
        },
    )??;
    Ok(())
}
