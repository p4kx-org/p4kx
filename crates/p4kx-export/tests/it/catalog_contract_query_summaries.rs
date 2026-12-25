// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractKey,
    ContractSnapshot, ContractSummaries, ContractSummary, with_contract_summaries,
    with_contract_summaries_from, with_contract_summary, with_contract_summary_from,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};
use serde_json::{Map, Value};

use super::{TestResult, full_catalog};
use crate::contracts_fixture;
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::spawns_fixture;

#[test]
fn contract_summaries_match_selected_canonical_rows_and_location_queries() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        contracts_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    verify_text_origins(&full_catalog(&archive)?)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let (expected, key) =
        parsed.with_contracts(CatalogRecordSelection::All, None, |snapshot| {
            let first = snapshot.rows.first().ok_or("a canonical contract")?;
            let guid = first.base.guid.value().ok_or("parent GUID")?.get();
            let sub = first.base.sub_contract_guid.value().map(|guid| guid.get());
            Ok::<_, Box<dyn Error>>((full_rows(&snapshot)?, ContractKey::new(guid, sub)))
        })??;
    parsed.with_contract_summaries(CatalogRecordSelection::All, None, |summary| {
        verify_summary(&summary, &expected)
    })??;
    let expected = parsed.with_contract(key, None, |snapshot| full_rows(&snapshot))??;
    session.with_contract_summary(key, None, |summary| verify_summary(&summary, &expected))??;
    let cancel = CancelToken::new();
    cancel.cancel();
    let cancelled =
        parsed.with_contract_summaries(CatalogRecordSelection::All, Some(&cancel), |_| true);
    assert!(
        matches!(cancelled, Err(p4kx_export::CatalogError::Cancelled)),
        "summaries use the session's cancellation boundary"
    );
    Ok(())
}

#[test]
fn one_shot_contract_summary_queries_match_parsed_view() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        contracts_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let languages = CatalogLanguageSelection::AllAvailable;
    let session = CatalogQuerySession::from_entry(&archive, &entry, languages, None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::All;
    let (all, key) = parsed.with_contract_summaries(selection, None, |summary| {
        assert_marker_inventory(&summary.source_inventory);
        let first = summary.rows.first().ok_or("a canonical summary")?;
        let parent = first.guid.value().ok_or("summary parent GUID")?.get();
        let sub = first.sub_contract_guid.value().map(|guid| guid.get());
        Ok::<_, Box<dyn Error>>((
            serde_json::to_value(&summary.rows)?,
            ContractKey::new(parent, sub),
        ))
    })??;
    let exact = parsed.with_contract_summary(key, None, summary_rows)??;
    assert_eq!(
        with_contract_summaries(&archive, selection, languages, None, summary_rows)??,
        all,
        "one-shot physical selection matches the parsed view"
    );
    assert_eq!(
        with_contract_summaries_from(&archive, &entry, selection, languages, None, summary_rows)??,
        all,
        "decoded-entry physical selection matches the parsed view"
    );
    assert_eq!(
        with_contract_summary(&archive, key, languages, None, summary_rows)??,
        exact,
        "one-shot logical selection matches the parsed view"
    );
    assert_eq!(
        with_contract_summary_from(&archive, &entry, key, languages, None, summary_rows)??,
        exact,
        "decoded-entry logical selection matches the parsed view"
    );
    Ok(())
}

#[test]
fn an_exact_location_link_survives_duplicate_names_and_a_nearer_override() -> TestResult {
    use crate::commodity_v3_fixture::{DcbOrigin, open};
    use crate::mission_property_sets_fixture::{database, generator, parameters};
    use crate::scoped_fixture::{object, property, scoped};
    use p4kx_export::catalog_queries::{LocationOverride, OtherLocationFilter};
    use p4kx_testkit::{TestInstance, TestValue};

    let origin = object(
        TestInstance::new("MissionProperty")
            .named("source-origin")
            .value("missionVariableName", TestValue::text("Place")),
    );
    let target = object(
        TestInstance::new("LocationCondition_SameLocation")
            .value("location", TestValue::pointer("source-origin")),
    );
    let source = generator([
        parameters(vec![property("Place", scoped([])), TestValue::Null, origin]),
        parameters(vec![property("Place", scoped([]))]),
        parameters(vec![property(
            "Destination",
            scoped([("otherLocationFilter", target)]),
        )]),
    ]);
    let (_dir, archive) = open(&database(source), DcbOrigin::Plain)?;
    with_contract_summaries(
        &archive,
        CatalogRecordSelection::All,
        CatalogLanguageSelection::AllAvailable,
        None,
        |mut summary| -> TestResult {
            let mut row = summary.rows.pop().ok_or("sub-contract")?;
            let handler = summary
                .location_set(row.property_set_guids[0])
                .ok_or("handler")?;
            let LocationOverride::Unique { property, .. } =
                summary.location_override(&row, "Destination")
            else {
                return Err("expected one destination".into());
            };
            let location = property.scoped_location.as_ref().ok_or("location")?;
            let Some(OtherLocationFilter::SameLocation(target)) = &location.other else {
                return Err("expected an explicit reference".into());
            };
            let link = target.location.as_ref().ok_or("link")?;
            assert!(matches!(summary.location_override(&row, "Place"),
                LocationOverride::Unique { set, slot: 0, .. } if set.guid != handler.guid));
            assert_eq!(
                handler.referenced_slot(&row, link).ok_or("exact slot")?.0,
                2
            );
            row.source_record_index = row.source_record_index.wrapping_add(1);
            assert!(handler.referenced_slot(&row, link).is_none());
            Ok(())
        },
    )??;
    Ok(())
}

#[test]
fn summary_keeps_linked_scope_layers_and_null_slots() -> TestResult {
    use crate::commodity_v3_fixture::{DcbOrigin, open};
    use crate::mission_property_sets_fixture::{database, generator, parameters};
    use crate::scoped_fixture::{property, scoped};
    use p4kx_testkit::{TestInstance, TestValue};

    let source = generator([
        parameters(vec![TestValue::Null, property("Place", scoped([]))]),
        parameters(vec![
            property(
                "Place",
                TestInstance::new("MissionPropertyValue_Boolean")
                    .value("value", TestValue::Bool(false)),
            ),
            property("Destination", scoped([])),
        ]),
        parameters(vec![
            property("Destination", scoped([])),
            TestValue::Null,
            property("Destination", scoped([])),
        ]),
    ]);
    let (_dir, archive) = open(&database(source), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let expected = parsed.with_contracts(all, None, |snapshot| full_rows(&snapshot))??;
    parsed.with_contract_summaries(all, None, |mut summary| {
        verify_summary(&summary, &expected)?;
        verify_scope_layers(&mut summary)
    })??;
    Ok(())
}

fn verify_scope_layers(summary: &mut ContractSummaries<'_>) -> TestResult {
    use p4kx_export::catalog_queries::LocationOverride;
    let row = summary
        .rows
        .iter()
        .find(|row| row.property_set_guids.len() == 3)
        .ok_or("all three scope layers")?;
    let [handler_guid, parent_guid, sub_guid] = row.property_set_guids.as_slice() else {
        return Err("expected three layer links".into());
    };
    for &guid in &row.property_set_guids {
        assert_eq!(
            summary.location_set(guid).ok_or("linked set")?.guid,
            guid,
            "lookup returns the original identity"
        );
    }
    let handler = summary.location_set(*handler_guid).ok_or("handler")?;
    assert!(
        matches!(summary.location_override(row, "Place"),
            LocationOverride::Unique { set, slot: 0, property }
            if set.guid == *parent_guid && property.scoped_location.is_none()),
        "a type change shadows the outer location"
    );
    assert!(
        matches!(summary.location_override(row, "Destination"),
            LocationOverride::Ambiguous { set, slots }
            if set.guid == *sub_guid && slots == [0, 2]),
        "duplicates keep their physical slots"
    );
    for name in ["", "elsewhere"] {
        assert!(
            matches!(
                summary.location_override(row, name),
                LocationOverride::NotDeclared
            ),
            "unnamed and undeclared variables have no match"
        );
    }
    let [None, Some(place)] = handler.properties.as_slice() else {
        return Err("expected a null slot followed by the original location".into());
    };
    assert!(
        place.scoped_location.is_some(),
        "the outer location remains readable"
    );
    summary.location_sets.retain(|set| set.guid != *sub_guid);
    assert!(
        matches!(summary.location_override(row, "Place"),
                LocationOverride::MissingSet(guid) if guid == *sub_guid),
        "an unresolved nearer layer prevents a false match in its parent"
    );
    Ok(())
}

fn summary_rows(summary: ContractSummaries<'_>) -> serde_json::Result<Value> {
    assert_marker_inventory(&summary.source_inventory);
    serde_json::to_value(summary.rows)
}

#[test]
fn contract_summaries_keep_locations_while_omitting_ship_spawn_tables() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        spawns_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let expected = parsed.with_contracts(CatalogRecordSelection::All, None, |snapshot| {
        assert!(
            !snapshot.ship_spawns.is_empty(),
            "the control publishes actual ship spawn descriptions"
        );
        assert!(
            !snapshot.location_queries.is_empty(),
            "the control publishes authored location queries"
        );
        full_rows(&snapshot)
    })??;
    session.with_contract_summaries(CatalogRecordSelection::All, None, |summary| {
        assert!(
            summary
                .rows
                .iter()
                .any(|row| !row.location_queries.is_empty()),
            "a summary keeps authored location-query links"
        );
        verify_summary(&summary, &expected)
    })??;
    Ok(())
}

#[path = "contract_ship_summaries.rs"]
mod ship_summaries;
#[path = "contract_summary_terms.rs"]
mod terms;

#[test]
fn summary_schema_keeps_both_mission_texts_protected() -> TestResult {
    let schema = serde_json::to_value(schemars::schema_for!(ContractSummary<'_>))?;
    for text in ["title", "description"] {
        assert_eq!(
            schema.pointer(&format!("/properties/{text}/x-gameText")),
            Some(&Value::Bool(true)),
            "{text} remains a protected game text field"
        );
    }
    Ok(())
}

#[path = "../support/contract_summary_projection.rs"]
mod projection;

fn full_rows(snapshot: &ContractSnapshot<'_>) -> Result<projection::Projection, Box<dyn Error>> {
    assert_marker_inventory(&snapshot.source_inventory);
    projection::detailed(snapshot)
}

fn verify_summary(
    summary: &ContractSummaries<'_>,
    expected: &projection::Projection,
) -> TestResult {
    assert_marker_inventory(&summary.source_inventory);
    assert_eq!(
        &projection::compact(summary)?,
        expected,
        "all projected fields and original slot order"
    );
    for row in &summary.rows {
        for field in [&row.title, &row.description] {
            if let Some(reference) = field.key.value() {
                assert!(
                    summary
                        .game_texts
                        .iter()
                        .any(|text| text.id().value() == Some(reference)),
                    "each original text key resolves in the summary's own protected text rows"
                );
            }
        }
    }
    Ok(())
}

fn verify_text_origins(catalog: &Value) -> TestResult {
    let rows = proof::rows(catalog, "/projections/missionTitles/rows")?;
    for name in ["title", "description"] {
        let path = format!("/{name}/translations");
        let translation = rows
            .iter()
            .filter_map(|row| row.pointer(&path).and_then(Value::as_object))
            .flat_map(Map::values)
            .find(|translation| translation.get("value").is_some_and(Value::is_string))
            .ok_or_else(|| format!("an actual localized {name}"))?;
        let references = proof::uses(catalog, translation)?;
        assert!(
            !references.is_empty(),
            "the Full localized {name} cites original inputs"
        );
        for used in references {
            proof::source(catalog, used)?;
        }
    }
    Ok(())
}
