// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{CancelToken, EvidenceStatus};
use p4kx_testkit::{DataForgeBuilder, TestStruct, TestType, TestValue};
use serde_json::{Value, json};

use crate::commodity_v3_fixture::{self as fixture, TestResult};
use crate::commodity_v3_fixture_records;
use crate::commodity_v3_origin_limit_fixture;
use crate::sdk_marker_values as markers;

#[test]
fn commodity_values_keep_fallbacks_presentations_and_selected_texts() -> TestResult {
    let (_folder, archive) = fixture::open(&fixture::database(), fixture::DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::Guid(fixture::guid(fixture::RESOURCE_FALLBACK).parse()?),
        CatalogRecordSelection::RecordIndex(u32::try_from(fixture::ALPHA_INDEX)?),
        CatalogRecordSelection::Guid(fixture::guid(fixture::RESOURCE).parse()?),
    ] {
        parsed
            .values_only()
            .with_commodities(selection, None, |values| -> TestResult {
                assert!(
                    values.projection_failures.is_empty(),
                    "healthy resource links"
                );
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "commodity evidence"
                );
                parsed.with_commodities(selection, None, |snapshot| -> TestResult {
                    assert_eq!(
                        values.available_languages, snapshot.available_languages,
                        "consulted locales"
                    );
                    markers::check(&snapshot.definitions, &values.definitions)?;
                    markers::check(&snapshot.presentations, &values.presentations)?;
                    markers::check(&snapshot.public_names, &values.public_names)?;
                    markers::check(&snapshot.game_texts, &values.game_texts)
                })?
            })??;
    }
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut called = false;
    let result =
        parsed
            .values_only()
            .with_commodities(CatalogRecordSelection::All, Some(&cancel), |_| {
                called = true;
            });
    assert!(
        matches!(result, Err(p4kx_export::CatalogError::Cancelled)),
        "commodity cancellation"
    );
    assert!(!called, "cancellation precedes the callback");
    Ok(())
}

#[test]
fn commodity_values_report_omitted_entities_separately_from_failed_reads() -> TestResult {
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("EntityClassDefinition")
                .array("Components", TestType::Int32)
                .array("StaticEntityClassData", TestType::Int32),
        )
        .record(commodity_v3_fixture_records::entity(
            fixture::ALPHA,
            "Valid",
            vec![],
            vec![],
        ))
        .record(commodity_v3_fixture_records::entity(
            fixture::BETA,
            "Malformed",
            vec![TestValue::Int32(1)],
            vec![],
        ));
    let (_folder, archive) = fixture::open(&database, fixture::DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    parsed
        .values_only()
        .with_commodities(all, None, |values| -> TestResult {
            assert_eq!(
                values.projection_failures,
                [1],
                "the omitted physical owner"
            );
            assert!(
                values.selection.unreadable_headers.is_empty(),
                "both headers decoded"
            );
            assert!(
                values.selection.unreadable_bodies.is_empty(),
                "both bodies decoded"
            );
            assert_eq!(values.definitions.len(), 1, "the usable owner remains");
            parsed.with_commodities(all, None, |checked| -> TestResult {
                assert_eq!(
                    checked.coverage.incomplete_fields,
                    [1],
                    "checked field coverage"
                );
                markers::check(&checked.definitions, &values.definitions)?;
                markers::check(&checked.presentations, &values.presentations)
            })?
        })??;
    Ok(())
}

#[test]
fn commodity_values_keep_blueprint_costs_as_a_fallback_source() -> TestResult {
    let database = commodity_v3_origin_limit_fixture::crafted_database();
    let (_folder, archive) = fixture::open(&database, fixture::DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let selection =
        CatalogRecordSelection::Guid(fixture::guid(fixture::RESOURCE_FALLBACK).parse()?);
    parsed
        .values_only()
        .with_commodities(selection, None, |values| -> TestResult {
            let [fallback] = values.definitions.as_slice() else {
                return Err("expected one resource admitted by the Blueprint cost".into());
            };
            assert_eq!(
                fallback.resource_fallback().value(),
                Some(&true),
                "resource fallback"
            );
            assert!(
                values.projection_failures.is_empty(),
                "the Blueprint cost was readable"
            );
            parsed.with_commodities(selection, None, |checked| -> TestResult {
                markers::check(&checked.definitions, &values.definitions)?;
                markers::check(&checked.presentations, &values.presentations)
            })?
        })??;
    Ok(())
}

#[test]
fn sdk_commodities_match_the_selected_catalog_rows_and_their_original_sources() -> TestResult {
    use crate::health_origin_assertions as proof;

    let (_folder, archive) = fixture::open(&fixture::database(), fixture::DcbOrigin::Encrypted)?;
    let built = build_catalog(&archive, fixture::options().with_full_provenance())?;
    let mut catalog = serde_json::from_slice(built.json())?;
    let definitions = "/definitions/commodities/rows";
    let presentations = "/projections/commodityPresentation/rows";
    assert_commodity_source_uses(
        proof::rows(&catalog, definitions)?
            .iter()
            .chain(proof::rows(&catalog, presentations)?),
        built.summary().source_inventory(),
        &catalog,
    )?;
    proof::project_marker_tables(&mut catalog, &[definitions, presentations])?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let alpha = fixture::guid(fixture::ALPHA).parse()?;
    let fallback = fixture::guid(fixture::RESOURCE_FALLBACK).parse()?;
    let represented = fixture::guid(fixture::RESOURCE).parse()?;
    let alpha_index = u32::try_from(fixture::ALPHA_INDEX)?;
    for (selection, wanted) in [
        (CatalogRecordSelection::All, None),
        (CatalogRecordSelection::Guid(alpha), Some(fixture::ALPHA)),
        (
            CatalogRecordSelection::Guid(fallback),
            Some(fixture::RESOURCE_FALLBACK),
        ),
        (
            CatalogRecordSelection::RecordIndex(alpha_index),
            Some(fixture::ALPHA),
        ),
        (
            CatalogRecordSelection::RecordIndex(1),
            Some(fixture::RESOURCE_FALLBACK),
        ),
    ] {
        parsed.with_commodities(selection, None, |snapshot| {
            assert_commodity_snapshot(&snapshot, &catalog, wanted)
        })??;
    }
    parsed.with_commodities(
        CatalogRecordSelection::Guid(represented),
        None,
        |snapshot| {
            assert!(
                snapshot.definitions.is_empty(),
                "a represented ResourceType is not a Commodity fallback"
            );
            assert_eq!(
                snapshot.presentations.len(),
                0,
                "a represented resource has no fallback presentation"
            );
        },
    )?;
    Ok(())
}

fn assert_commodity_snapshot(
    snapshot: &p4kx_export::catalog_queries::commodities::CommoditySnapshot<'_>,
    catalog: &Value,
    wanted: Option<u128>,
) -> TestResult {
    for (scope, failures) in [
        ("selected headers", &snapshot.coverage.unreadable_headers),
        ("selected bodies", &snapshot.coverage.unreadable_bodies),
        (
            "dependency headers",
            &snapshot.dependency_coverage.unreadable_headers,
        ),
        (
            "dependency bodies",
            &snapshot.dependency_coverage.unreadable_bodies,
        ),
    ] {
        assert_eq!(
            failures.as_slice(),
            &[] as &[u32],
            "the fixture reads all {scope}"
        );
    }
    assert_eq!(
        &json!(snapshot.availability),
        fixture::at(catalog, "/definitions/commodities/availability")?,
        "definition availability matches the catalog"
    );
    let definitions: Vec<Value> =
        serde_json::from_slice(&serde_json::to_vec(&snapshot.definitions)?)?;
    let presentations: Vec<Value> =
        serde_json::from_slice(&serde_json::to_vec(&snapshot.presentations)?)?;
    if let Some(wanted) = wanted {
        assert_eq!(
            definitions.as_slice(),
            std::slice::from_ref(fixture::definition(catalog, wanted)?),
            "selected definition matches its catalog row"
        );
        assert_eq!(
            presentations.as_slice(),
            std::slice::from_ref(fixture::presentation(catalog, wanted)?),
            "selected presentation matches its catalog row"
        );
    } else {
        assert_eq!(
            &json!(definitions),
            fixture::at(catalog, "/definitions/commodities/rows")?,
            "all definitions match the canonical catalog order and values"
        );
        assert_eq!(
            &json!(presentations),
            fixture::at(catalog, "/projections/commodityPresentation/rows")?,
            "all presentations match the canonical catalog order and values"
        );
    }
    crate::sdk_fixture_catalogs::assert_marker_inventory(&snapshot.source_inventory);
    Ok(())
}

fn assert_commodity_source_uses<'row>(
    rows: impl Iterator<Item = &'row Value>,
    inventory: &p4kx_extraction::SourceInventory,
    catalog: &Value,
) -> TestResult {
    let mut needed = BTreeSet::new();
    for row in rows {
        collect_commodity_refs(row, &mut needed);
    }
    assert!(
        !needed.is_empty(),
        "the fixtures retain original source uses"
    );
    let sources: std::collections::BTreeMap<_, _> = inventory
        .iter_sources()
        .map(|source| (source.id().as_str(), source))
        .collect();
    let catalog_uses = crate::health_origin_assertions::rows(catalog, "/provenance/uses")?;
    let catalog_uses: std::collections::BTreeMap<_, _> = catalog_uses
        .iter()
        .filter_map(|row| Some((row.get("id")?.as_str()?, row)))
        .collect();
    for used in inventory.iter_uses() {
        let id = used.id().as_str();
        if needed.remove(id) {
            let catalog_use = catalog_uses.get(id).ok_or("Catalog source use")?;
            assert_eq!(
                serde_json::to_value(used)?,
                **catalog_use,
                "source use {id} is identical"
            );
            let source = used.source().as_str();
            assert_eq!(
                serde_json::to_value(sources.get(source).ok_or("SDK physical source")?)?,
                *crate::health_origin_assertions::source(catalog, catalog_use)?,
                "physical source {source} is identical"
            );
        }
    }
    assert!(
        needed.is_empty(),
        "every returned field resolves in the snapshot"
    );
    Ok(())
}

fn collect_commodity_refs<'row>(value: &'row Value, output: &mut BTreeSet<&'row str>) {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_commodity_refs(value, output);
            }
        }
        Value::Object(fields) => {
            if let Some(ids) = fields.get("sourceUsesRefs").and_then(Value::as_array) {
                output.extend(ids.iter().filter_map(Value::as_str));
            }
            for child in fields.values() {
                collect_commodity_refs(child, output);
            }
        }
        _ => {}
    }
}

#[test]
fn commodity_sdk_guid_selection_keeps_physical_aliases_and_point_reads_stay_local() -> TestResult {
    use p4kx_testkit::TestRecord;

    let database = fixture::database().record(TestRecord::new(
        fixture::ALPHA,
        "EntityClassDefinition",
        "EntityClassDefinition.AlphaAlias",
        "libs/foundry/records/entities/commodities/alpha_alias.xml",
    ));
    let (_folder, archive) = fixture::open(&database, fixture::DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let guid = fixture::guid(fixture::ALPHA).parse()?;
    let first = u32::try_from(fixture::ALPHA_INDEX)?;
    let positions =
        parsed.with_commodities(CatalogRecordSelection::Guid(guid), None, |snapshot| {
            snapshot
                .definitions
                .iter()
                .filter_map(|row| row.source().record_index().value().copied())
                .collect::<Vec<_>>()
        })?;
    let [a, alias] = positions.as_slice() else {
        return Err("expected both physical GUID aliases".into());
    };
    assert_eq!(*a, first, "the original physical row comes first");
    assert!(*alias > first, "the alias retains its later physical index");

    parsed.with_commodities(
        CatalogRecordSelection::RecordIndex(*alias),
        None,
        |snapshot| {
            assert_eq!(
                snapshot.definitions.len(),
                1,
                "only the selected definition is returned"
            );
            assert_eq!(
                snapshot.presentations.len(),
                1,
                "only the selected presentation is returned"
            );
            crate::sdk_fixture_catalogs::assert_marker_inventory(&snapshot.source_inventory);
            assert!(
                snapshot.dependency_coverage.unreadable_bodies.is_empty(),
                "the selected unlinked alias has no unreadable dependencies"
            );
        },
    )?;
    Ok(())
}
