// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::hint;
use std::io::{self, Write as _};
use std::time::Instant;

use p4kx_extraction::{Archive, CancelToken, DataForge, Guid, OriginDigestWriter};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, watchdog};

use super::Dependencies;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::mission_places::trace;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn guid_lookup_replays_every_physical_candidate_and_honors_cancellation() -> TestResult {
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("Owner"))
        .record(TestRecord::new(1, "Owner", "Owner.First", "first.xml"))
        .record(TestRecord::new(2, "Owner", "Owner.Second", "second.xml"))
        .record(TestRecord::new(1, "Owner", "Owner.Third", "third.xml"))
        .build();
    let forge = DataForge::open(&bytes)?;
    let guid = forge.record(0).ok_or("first owner")?.guid();
    let dependencies = Dependencies::new(&forge, None)?;
    assert_eq!(
        dependencies.by_guid.get(&guid).map(Vec::as_slice),
        Some([0, 2].as_slice()),
        "duplicates keep definition order"
    );
    compare(&dependencies, &[guid, Guid::default(), guid]);
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            Dependencies::new(&forge, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "index construction stops at the first checkpoint"
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_contract_guid_indexes() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    watchdog::start();
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let isolated = session.parsed(None)?;
    let mut previous = None;
    for run in ["cold", "reused"] {
        let start = Instant::now();
        let (result, keys) = trace::capture(|| {
            parsed.with_contract_summaries(CatalogRecordSelection::All, None, |summary| {
                let elapsed = start.elapsed();
                let mut digest = OriginDigestWriter::new(io::sink());
                write!(digest, "{summary:?}")?;
                Ok::<_, io::Error>((elapsed, summary.rows.len(), digest.finish()?))
            })
        });
        let (elapsed, rows, result) = result??;
        assert!(!keys.is_empty(), "the query needs dependency lookups");
        writeln!(
            io::stderr().lock(),
            "BENCH {run} query_ms={} summaries={} lookups={}",
            elapsed.as_millis(),
            rows,
            keys.len()
        )?;
        if let Some(first) = previous.as_ref() {
            assert_eq!(
                first, &result,
                "same summaries, locations, source data and coverage"
            );
        }
        previous = Some(result);
        isolated.project_fallible(None, |_, _, forge| measure(forge, &keys))?;
    }
    Ok(())
}

fn measure(forge: &DataForge<'_>, keys: &[Guid]) -> TestResult {
    let start = Instant::now();
    let dependencies = Dependencies::new(forge, None)?;
    let map_build = start.elapsed();
    let payload: usize = dependencies
        .by_guid
        .values()
        .map(|rows| size_of::<(Guid, Vec<u32>)>() + rows.capacity() * size_of::<u32>())
        .sum();
    let first = keys.first().ok_or("empty trace")?;
    let indexed = forge.records_by_guid_if_indexed(*first).is_some();
    let start = Instant::now();
    hint::black_box(forge.records_by_guid(*first).count());
    let direct_build = start.elapsed();
    let start = Instant::now();
    for guid in keys {
        for &position in positions(&dependencies, *guid) {
            hint::black_box(forge.record(position));
        }
    }
    let map_lookup = start.elapsed();
    let start = Instant::now();
    for guid in keys {
        for record in forge.records_by_guid(*guid) {
            hint::black_box(record);
        }
    }
    let direct_lookup = start.elapsed();
    compare(&dependencies, keys);
    writeln!(
        io::stderr().lock(),
        "BENCH map_build_us={} map_lookup_us={} map_payload_bytes={} indexed={indexed} direct_first_us={} direct_lookup_us={} direct_payload_bytes={}",
        map_build.as_micros(),
        map_lookup.as_micros(),
        payload,
        direct_build.as_micros(),
        direct_lookup.as_micros(),
        forge.record_count() * size_of::<u32>()
    )?;
    Ok(())
}

fn positions<'read>(dependencies: &'read Dependencies<'_>, guid: Guid) -> &'read [u32] {
    dependencies.by_guid.get(&guid).map_or(&[], Vec::as_slice)
}

fn compare(dependencies: &Dependencies<'_>, keys: &[Guid]) {
    for guid in keys {
        let direct = dependencies
            .forge
            .records_by_guid(*guid)
            .map(|record| record.index());
        assert!(
            direct.eq(positions(dependencies, *guid).iter().copied()),
            "all physical candidates agree in order"
        );
    }
}
