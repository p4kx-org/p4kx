// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, EvidenceStatus, Filter};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, entity_schema};
use serde_json::{Value, json};

use crate::StoreSlugSummary;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::contract_store_slugs::ShipStoreSlug;

use super::{
    CatalogError, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, StoreSlugs,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn compare_preview(rows: &[ShipStoreSlug<'_>], checked: &Value) -> TestResult {
    let mut actual = serde_json::to_value(rows)?;
    let objects = actual.as_array_mut().ok_or("expected Store rows")?;
    for (row, object) in rows.iter().zip(objects) {
        assert!(matches!(row.evidence(), Some(EvidenceStatus::Unassessed)));
        assert_eq!(
            object
                .as_object_mut()
                .ok_or("expected Store row")?
                .remove("evidence"),
            Some(json!("unassessed")),
            "Store row for {}",
            row.slug()
        );
    }
    assert_eq!(&actual, checked, "all mapping fields and order");
    Ok(())
}

fn compare_store_values(
    parsed: &ParsedCatalogQueries<'_>,
    mapping: &StoreSlugs,
    filter: Option<&Filter>,
) -> TestResult {
    use crate::options::CatalogStage;
    use crate::variants::observation::Observer;

    parsed.with_store_mapping(mapping, filter, None, |checked| -> TestResult {
        let observer = Observer::default();
        let stage = CatalogStage::ProjectShipVariants;
        let _ = observer.phase(stage);
        parsed
            .values_only()
            .with_store_mapping(mapping, filter, None, |plain| -> TestResult {
                let survey = observer.phase(stage).expect("started survey");
                assert_eq!(survey.reads.walks, 0, "no original-field index");
                assert_eq!(survey.reads.inspections, 0, "no dependency walk");
                assert!(matches!(plain.evidence, EvidenceStatus::Unassessed));
                assert!(checked.rows().iter().all(|row| row.evidence().is_none()));
                compare_preview(plain.rows, &serde_json::to_value(checked.rows())?)?;
                assert_eq!(
                    plain.summary,
                    checked.summary(),
                    "curated mapping counts and stale targets"
                );
                assert_eq!(plain.filter, checked.filter(), "filter");
                assert_eq!(plain.build, checked.build(), "build");
                let coverage = checked.coverage();
                if filter.is_none() {
                    assert_eq!(
                        plain.selection.unreadable_bodies,
                        [2],
                        "unreadable physical alias"
                    );
                    assert!(
                        plain.rows.iter().any(|row| row.slug() == "Active"),
                        "readable alias resolves"
                    );
                }
                assert_eq!(
                    plain.selection.unreadable_headers, coverage.unreadable_headers,
                    "headers"
                );
                assert_eq!(
                    plain.selection.unreadable_bodies, coverage.unreadable_bodies,
                    "bodies"
                );
                assert_eq!(
                    plain.selection.skipped_leftovers, coverage.skipped_leftovers,
                    "leftovers"
                );
                Ok(())
            })?
    })?
}

fn check_combined(parsed: &ParsedCatalogQueries<'_>, mapping: &StoreSlugs) -> TestResult {
    compare_store_values(parsed, mapping, None)?;
    compare_store_values(parsed, mapping, Some(&Filter::new("spaceships/")))?;
    compare_store_values(parsed, mapping, Some(&Filter::new("missing/")))?;
    let (expected, expected_summary) =
        parsed.with_store_mapping(mapping, None, None, |snapshot| {
            (
                serde_json::to_value(snapshot.rows()),
                snapshot.summary().clone(),
            )
        })?;
    let expected = expected?;
    let preview = |rows: &[ShipStoreSlug<'_>], summary: &StoreSlugSummary| -> TestResult {
        assert_eq!(
            summary, &expected_summary,
            "mapping counts and stale targets"
        );
        compare_preview(rows, &expected)
    };
    let compare = |rows: &[ShipStoreSlug<'_>], summary: &StoreSlugSummary| -> TestResult {
        assert_eq!(
            serde_json::to_value(rows)?,
            expected,
            "all curated identities"
        );
        assert_eq!(
            summary, &expected_summary,
            "mapping counts and stale targets"
        );
        Ok(())
    };
    let coverage = parsed.with_ship_index(CatalogRecordSelection::All, None, |index| {
        index.coverage().clone()
    })?;
    parsed.values_only().with_index_mapping(
        mapping,
        None,
        |ships, rows, summary| -> TestResult {
            assert_eq!(
                ships.rows.len(),
                2,
                "physical index used for Store resolution"
            );
            assert!(matches!(ships.evidence, EvidenceStatus::Unassessed));
            preview(rows, summary)
        },
    )??;
    parsed.values_only().with_source_mapping(
        mapping,
        None,
        |ships, rows, summary| -> TestResult {
            assert!(matches!(ships.evidence, EvidenceStatus::Unassessed));
            preview(rows, summary)
        },
    )??;
    parsed.with_index_mapping(mapping, None, |ships, rows, summary| -> TestResult {
        assert_eq!(ships.coverage(), &coverage, "complete physical coverage");
        assert_eq!(ships.rows().len(), 2, "complete physical Ship list");
        compare(rows, summary)
    })??;
    check_source_mapping(parsed, mapping, compare)
}

fn check_source_mapping(
    parsed: &ParsedCatalogQueries<'_>,
    mapping: &StoreSlugs,
    compare: impl FnOnce(&[ShipStoreSlug<'_>], &StoreSlugSummary) -> TestResult,
) -> TestResult {
    let (sources, dependencies) =
        parsed.with_ship_sources(CatalogRecordSelection::All, None, |ships| {
            (
                ships.coverage().clone(),
                serde_json::to_value(ships.dependency_coverage()),
            )
        })?;
    parsed.with_source_mapping(mapping, None, |ships, rows, summary| -> TestResult {
        assert_eq!(ships.coverage(), &sources, "full source coverage");
        assert_eq!(
            ships.rows().len(),
            2,
            "all source rows before Store matching"
        );
        assert_eq!(
            serde_json::to_value(ships.dependency_coverage())?,
            dependencies?
        );
        compare(rows, summary)
    })??;
    Ok(())
}

#[test]
fn cancelled_store_queries_do_not_call_consumers() -> TestResult {
    let (_dir, archive) = open()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut called = false;
    let values = parsed
        .values_only()
        .with_ship_index_and_store_slugs(Some(&cancel), |_, _, _| called = true);
    assert!(
        matches!(values, Err(CatalogError::Cancelled)),
        "cancelled preview"
    );
    let combined = parsed.with_ship_index_and_store_slugs(Some(&cancel), |_, _, _| called = true);
    assert!(
        matches!(combined, Err(CatalogError::Cancelled)),
        "combined Store query"
    );
    let sources = parsed.with_ship_sources_and_store_slugs(Some(&cancel), |_, _, _| called = true);
    assert!(
        matches!(sources, Err(CatalogError::Cancelled)),
        "combined Ship sources"
    );
    let filter = Filter::new("spaceships/");
    let filtered = parsed.with_ship_store_slugs(Some(&filter), Some(&cancel), |_| called = true);
    assert!(
        matches!(filtered, Err(CatalogError::Cancelled)),
        "filtered Store query"
    );
    let values = parsed
        .values_only()
        .with_ship_store_slugs(None, Some(&cancel), |_| called = true);
    assert!(
        matches!(values, Err(CatalogError::Cancelled)),
        "Store values"
    );
    assert!(!called, "no callback after cancellation");
    Ok(())
}

#[test]
fn distinct_store_identities_resolve_to_one_physical_ship() -> TestResult {
    const MAPPING: &str = r#"{"format":1,"ships":[
        {"slug":"Active-Edition","rsiId":2,"storeName":"Active","className":"Active","guid":"00000000-0000-0000-0000-000000000001","retired":false},
        {"slug":"Active","rsiId":1,"storeName":"Active","className":"Active","guid":"00000000-0000-0000-0000-000000000001","retired":false}
    ]}"#;
    let mapping = StoreSlugs::parse(MAPPING)?;
    let (_dir, archive) = open()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    check_combined(&parsed, &mapping)?;
    parsed.with_store_mapping(&mapping, None, None, |scope| -> TestResult {
        let [standard, edition] = scope.rows() else {
            return Err("one physical Ship must retain both Store identity rows".into());
        };
        assert_eq!(
            [
                (standard.rsi_id(), standard.slug()),
                (edition.rsi_id(), edition.slug())
            ],
            [(1, "Active"), (2, "Active-Edition")],
            "the two Store identities retain their independent keys in slug order"
        );
        assert_eq!(
            standard.ship_guid().map(|guid| guid.to_string()).as_deref(),
            Some("00000000-0000-0000-0000-000000000001"),
            "the source GUID of the physical fixture Ship resolves"
        );
        assert_eq!(
            (edition.ship_guid(), edition.class_name()),
            (standard.ship_guid(), Some("Active")),
            "the reverse GUID and class join includes both Store identities"
        );
        Ok(())
    })??;
    Ok(())
}

#[test]
fn retired_scope_keeps_missing_owners_and_checks_reappearing_guid_aliases() -> TestResult {
    const MAPPING: &str = r#"{"format":1,"ships":[
        {"slug":"Active","rsiId":1,"storeName":"Active","className":"Active","guid":"00000000-0000-0000-0000-000000000001","retired":false},
        {"slug":"Missing","rsiId":2,"storeName":"Missing","className":"Old","guid":"00000000-0000-0000-0000-000000000002","retired":true},
        {"slug":"Revived","rsiId":3,"storeName":"Revived","className":"Old","guid":"00000000-0000-0000-0000-000000000003","retired":true}
    ]}"#;
    let mapping = StoreSlugs::parse(MAPPING)?;
    let (_dir, archive) = open()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    check_combined(&parsed, &mapping)?;
    parsed.with_store_mapping(&mapping, None, None, |scope| -> TestResult {
        let [active, retired] = scope.rows() else {
            return Err("both the active and absent retired mapping must be visible".into());
        };
        assert_eq!(active.slug(), "Active", "the active mapping resolves");
        assert_eq!(
            retired.slug(),
            "Missing",
            "the absent original GUID retains its retired row"
        );
        assert!(retired.is_retired(), "the retired flag is explicit");
        assert_eq!(
            retired.ship_guid(),
            None,
            "the retired row has no Ship target"
        );
        assert_eq!(
            retired.class_name(),
            None,
            "the retired row has no active class"
        );
        assert_eq!(
            scope.summary().stale,
            ["Revived"],
            "any admitted physical Ship with that GUID makes the retired mapping stale"
        );
        Ok(())
    })??;
    let filter = Filter::new("spaceships/");
    parsed.with_store_mapping(&mapping, Some(&filter), None, |scope| {
        assert_eq!(
            scope
                .rows()
                .iter()
                .map(ShipStoreSlug::slug)
                .collect::<Vec<_>>(),
            ["Active"],
            "a literal Filter keeps only resolving active mappings"
        );
        assert!(
            scope.summary().stale.is_empty(),
            "filtered selections make no stale assertion"
        );
    })?;
    Ok(())
}

fn open() -> Result<(tempfile::TempDir, Archive), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("retired-slug-scope.p4k");
    let database = entity_schema(DataForgeBuilder::new().version(8))
        .record(
            TestEntity::new(
                1,
                "Active",
                "libs/foundry/records/entities/spaceships/active.xml",
            )
            .record(),
        )
        .record(
            TestEntity::new(
                3,
                "RevivedAlias",
                "libs/foundry/records/entities/spaceships/revived.xml",
            )
            .record(),
        )
        .record(
            TestEntity::new(
                1,
                "UnreadableAlias",
                "libs/foundry/records/entities/spaceships/unreadable.xml",
            )
            .record()
            .with_instance_index(u16::MAX),
        );
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database.build()))
        .write_to(&path)?;
    Ok((dir, Archive::open(path)?))
}
