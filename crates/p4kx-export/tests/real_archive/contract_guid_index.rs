// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write as _};
use std::time::Instant;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::contract_guid_trace::{self, Strategy};
use p4kx_extraction::{Archive, OriginDigestWriter};
use p4kx_testkit::watchdog;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_contract_map() -> TestResult {
    measure(Strategy::Map)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_contract_direct() -> TestResult {
    measure(Strategy::Direct)
}

fn measure(strategy: Strategy) -> TestResult {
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
    let mut previous = None;
    for run in ["cold", "reused"] {
        let start = Instant::now();
        let (result, counts) = contract_guid_trace::capture(strategy, || {
            parsed.with_contract_summaries(CatalogRecordSelection::All, None, |summary| {
                let elapsed = start.elapsed();
                let mut digest = OriginDigestWriter::new(io::sink());
                write!(digest, "{summary:?}")?;
                Ok::<_, io::Error>((
                    elapsed,
                    summary.rows.len(),
                    summary.location_queries.len(),
                    digest.finish()?,
                ))
            })
        });
        let (elapsed, rows, locations, result) = result??;
        assert!(
            counts.candidate_counts > 0 && counts.positions > 0,
            "preparation reads physical candidates"
        );
        assert!(
            counts.publications > 0 && counts.places > 0,
            "publication and reverse place searches are exercised"
        );
        writeln!(
            io::stderr().lock(),
            "BENCH {run} strategy={strategy:?} query_us={} summaries={rows} locations={locations} {counts:?} result={result:?}",
            elapsed.as_micros()
        )?;
        if let Some(first) = previous.as_ref() {
            assert_eq!(
                first, &result,
                "same summaries, locations, source data and coverage"
            );
        }
        previous = Some(result);
    }
    Ok(())
}
