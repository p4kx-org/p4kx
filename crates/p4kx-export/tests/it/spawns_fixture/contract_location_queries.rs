// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::contract_locations::{
    ContractLocationSelection, ContractLocationSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, LocationQuery, ProvenanceMode,
};
use p4kx_export::{CatalogOptions, build_catalog};
use p4kx_extraction::{Archive, CancelToken, Guid, InputScope, SourceLocation};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord};
use serde_json::Value;

use super::generator_query::LOCATIONS;
use super::{
    BROKER, TEMPLATE, array, broker, generator_query, location, structures, tag_records,
    template_query,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[test]
fn contract_location_queries_use_physical_owner_content_and_original_markers() -> TestResult {
    let tags = tag_records();
    let first = u32::try_from(tags.len())?;
    let records = tags
        .into_iter()
        .chain([generator_query::generator(), generator_query::generator()]);
    let forge = records.fold(
        structures::structures(DataForgeBuilder::new().version(8)),
        DataForgeBuilder::record,
    );
    let (_folder, archive) = open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let full = session.with_provenance_mode(ProvenanceMode::Full);
    let parsed = full.parsed(None)?;

    let key = parsed.with_contract_location_queries(
        ContractLocationSelection::owner(first),
        None,
        |result| -> TestResult<_> {
            assert_eq!(result.rows.len(), 2);
            assert_eq!(result.occurrences.len(), 2);
            check_full_source(&result, first);
            Ok(result.rows[0].guid.get())
        },
    )??;

    parsed.with_contract_location_queries(
        ContractLocationSelection::content(first + 1, key),
        None,
        |result| {
            assert_eq!(result.rows.len(), 1);
            assert_eq!(result.rows[0].guid.get(), key);
            assert_eq!(result.record_index, first + 1);
            assert_eq!(result.occurrences.len(), 1);
        },
    )?;
    parsed.with_contract_location_queries(
        ContractLocationSelection::owner(u32::MAX),
        None,
        |result| {
            assert!(
                result.owner_guid.is_none()
                    && result.rows.is_empty()
                    && !result.tag_ancestry_surveyed
            );
        },
    )?;
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert!(
        parsed
            .with_contract_location_queries(
                ContractLocationSelection::owner(first),
                Some(&cancelled),
                |_| ()
            )
            .is_err()
    );
    Ok(())
}

fn check_full_source(result: &ContractLocationSnapshot<'_>, owner: u32) {
    assert!(result.failures.is_empty(), "{:?}", result.failures);
    for row in &result.occurrences {
        let origin = row.query_guid.origin();
        assert_eq!(origin.contains_encrypted_source(), Some(true));
        assert!(result.source_inventory.iter_uses().any(|used| {
            origin.source_uses_refs().contains(used.id()) && used.scope() == InputScope::Payload
                && matches!(used.location(), SourceLocation::Subresource { namespace, indices, .. }
                    if namespace == "dataforgeValue" && indices.as_slice() == [u64::from(owner),row.value_ordinal])
        }));
    }
}

#[test]
fn contract_location_queries_keep_aliases_and_report_unreadable_properties() -> TestResult {
    let tags = tag_records();
    let owner = u32::try_from(tags.len())?;
    let template = TestRecord::new(
        TEMPLATE,
        "ContractTemplate",
        "ContractTemplate.Delivery",
        "libs/foundry/records/contracts/contracttemplates/delivery.xml",
    )
    .value(
        "contractProperties",
        array(vec![
            location("First", "", None),
            super::template_values::mystery_location("Unsupported", false),
            location("Second", "", None),
        ]),
    );
    let forge = tags.into_iter().chain([template]).fold(
        structures::structures(DataForgeBuilder::new().version(8)),
        DataForgeBuilder::record,
    );
    let (_folder, archive) = open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    parsed.with_contract_location_queries(
        ContractLocationSelection::owner(owner),
        None,
        |result| {
            assert_eq!(result.rows.len(), 1);
            assert_eq!(result.occurrences.len(), 2);
            assert!(result.occurrences[0].value_ordinal < result.occurrences[1].value_ordinal);
            assert_eq!(
                result.occurrences[0].query_guid.value(),
                result.occurrences[1].query_guid.value()
            );
            assert_eq!(result.failures.len(), 1);
            assert_eq!(result.coverage.incomplete_fields, [owner]);
        },
    )?;
    parsed.with_contract_location_queries(
        ContractLocationSelection::content(owner, Guid::default()),
        None,
        |result| {
            assert!(result.owner_guid.is_some());
            assert!(result.rows.is_empty() && result.occurrences.is_empty());
            assert_eq!(result.coverage.incomplete_fields, [owner]);
        },
    )?;
    Ok(())
}

#[test]
fn contract_location_queries_match_the_canonical_content_for_original_owner_families() -> TestResult
{
    let broker = broker::entry(
        BROKER,
        "delivery",
        "libs/foundry/records/missionbroker/delivery.xml",
    )
    .value(
        "properties",
        array(vec![location("Location", "", Some((1, 2)))]),
    );
    for record in [
        generator_query::generator(),
        template_query::template(TEMPLATE, "Fixture", 3),
        broker,
    ] {
        with_direct_parity(record, ProvenanceMode::MarkersOnly, |_| Ok(()))?;
    }
    Ok(())
}

pub(crate) fn with_direct_parity<T>(
    record: TestRecord,
    mode: ProvenanceMode,
    inspect: impl FnOnce(&[LocationQuery]) -> TestResult<T>,
) -> TestResult<T> {
    let tags = tag_records();
    let physical = u32::try_from(tags.len())?;
    let source = tags
        .into_iter()
        .chain([record, super::template_parts::owner()]);
    let forge = source.fold(
        structures::structures(DataForgeBuilder::new().version(8)),
        DataForgeBuilder::record,
    );
    let (_folder, archive) = open(&forge)?;
    let producer = build_catalog(
        &archive,
        CatalogOptions {
            publication_mode: p4kx_export::CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH)
        }
        .with_full_provenance(),
    )?;
    let document: Value = serde_json::from_slice(producer.json())?;
    let canonical = document.pointer(LOCATIONS).ok_or("canonical locations")?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?
            .with_provenance_mode(mode);
    session.with_contract_location_queries(
        ContractLocationSelection::owner(physical),
        None,
        |result| -> TestResult<T> {
            assert!(result.owner_guid.is_some());
            assert!(
                !result.rows.is_empty(),
                "positive location content at owner {physical}"
            );
            assert_eq!(
                serde_json::to_value(&result.rows)?,
                *canonical,
                "selected owner rows equal the producer"
            );
            if mode == ProvenanceMode::Full {
                check_full_source(&result, physical);
            } else {
                assert!(result.occurrences.iter().all(|row| {
                    let origin = row.query_guid.origin();
                    origin.contains_encrypted_source() == Some(true)
                        && origin.source_uses_refs().is_empty()
                }));
            }
            inspect(&result.rows)
        },
    )?
}

fn open(forge: &DataForgeBuilder) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::v2()
        .entry(TestEntry::zstd("Data/Game2.dcb", forge.build()).encrypted())
        .entry(super::english())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok((folder, archive))
}
