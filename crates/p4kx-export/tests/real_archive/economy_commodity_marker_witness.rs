// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{TestRecord, test_key, write_build_manifest};
use serde_json::Value;

use super::{Census, Evidence, Family, QUERIES, observe, observe_commodities};
use crate::authored_component_witness::compare_marker_row;
use crate::commodity_v3_fixture::{self as fixture, DcbOrigin};
use crate::real_archive_catalog_table_parity::{GuidHeaders, Origins, TestResult, wire_row};

#[test]
fn commodity_marker_evidence_pairs_shared_guids_with_distinct_original_headers() -> TestResult {
    let (storage, archive) = alias_archive()?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut retained =
        Evidence::retained(&archive, Census::parse(CENSUS)?, storage.path(), &entry)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..fixture::options()
    };
    let catalog: Value =
        serde_json::from_slice(build_catalog(&archive, options.with_full_provenance())?.json())?;
    let originals = catalog
        .pointer("/projections/commodityPresentation/rows")
        .and_then(Value::as_array)
        .ok_or("missing Full Commodity presentations")?;
    let mut origins = Origins::default();
    origins.extend_export_document(&catalog, originals)?;
    origins.verify_in_document(&catalog)?;
    let parsed = session.parsed(None)?;
    for family in QUERIES
        .into_iter()
        .filter(|family| *family != Family::Commodities)
    {
        observe(&parsed, family, &mut retained)?;
    }
    let sdk = aliases(
        &archive,
        &parsed,
        &mut GuidHeaders::new(&entry)?,
        &mut retained,
    )?;
    assert_eq!(
        sdk.iter()
            .map(|(reference, _)| reference)
            .collect::<BTreeSet<_>>()
            .len(),
        2,
        "two different original GUID header uses must survive their common GUID value"
    );
    retained.finish()?;
    compare_aliases(&sdk, originals.iter())?;
    assert!(
        compare_aliases(&sdk, originals.iter().rev()).is_err(),
        "swapping the two equal GUID owners must invalidate the proof"
    );
    Ok(())
}

const CENSUS: &str = "0:0,2:0,2:0,0:0,0:0,0:0,0:0";

fn aliases(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    headers: &mut GuidHeaders<'_>,
    retained: &mut Evidence<'_, '_>,
) -> TestResult<Vec<(String, Value)>> {
    parsed.with_commodities(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult<Vec<_>> {
            observe_commodities(
                &snapshot,
                &mut Evidence::cold(archive, Census::parse(CENSUS)?),
            )?;
            observe_commodities(&snapshot, retained)?;
            snapshot
                .definitions
                .iter()
                .zip(&snapshot.presentations)
                .map(|(definition, presentation)| {
                    let original = definition.source();
                    let index = *original
                        .record_index()
                        .value()
                        .ok_or("missing physical Commodity index")?;
                    let guid = *original
                        .guid()
                        .value()
                        .ok_or("missing physical Commodity GUID")?;
                    Ok((
                        headers.reference(index, guid)?.as_str().to_owned(),
                        wire_row(presentation)?,
                    ))
                })
                .collect()
        },
    )?
}

fn alias_archive() -> TestResult<(tempfile::TempDir, Archive)> {
    let database = ["Copper", "CopperAlias"].into_iter().fold(
        crate::commodity_v3_fixture_schema::database(),
        |database, name| {
            database.record(TestRecord::new(
                fixture::ALPHA,
                "EntityClassDefinition",
                format!("EntityClassDefinition.{name}"),
                format!("libs/foundry/records/entities/commodities/{name}.xml"),
            ))
        },
    );
    let (storage, _) = fixture::open(&database, DcbOrigin::Encrypted)?;
    write_build_manifest(storage.path(), "fixture", "1.2.3", "456", "economy-markers")?;
    let archive = Archive::open_with_key(storage.path().join("fixture.p4k"), Some(test_key()))?;
    Ok((storage, archive))
}

fn compare_aliases<'a>(
    sdk: &[(String, Value)],
    originals: impl ExactSizeIterator<Item = &'a Value>,
) -> TestResult {
    if sdk.len() != originals.len() {
        return Err("the physical presentation counts differ".into());
    }
    for ((reference, marker), original) in sdk.iter().zip(originals) {
        let header = original
            .pointer("/commodityGuid/sourceUsesRefs")
            .and_then(Value::as_array)
            .map(Vec::as_slice);
        if !matches!(header, Some([value]) if value.as_str() == Some(reference.as_str())) {
            return Err("the Full Commodity row moved to a different original GUID header".into());
        }
        compare_marker_row(original, marker)?;
    }
    Ok(())
}
