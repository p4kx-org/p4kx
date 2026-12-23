// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Instant;

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{Archive, ArchiveWatch, Language};

use super::{
    Digest, ReadScope, Routes, Schedule, TestResult, contracts, mining, mission_locations,
};
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_language_projections() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let schedule = Schedule::configured()?;
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let watch = ArchiveWatch::new(&archive);
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let scope = ReadScope {
        parsed: &parsed,
        build: archive
            .build()
            .ok_or("the selected Archive lacks a Build")?,
        cancel: None,
    };
    let start = Instant::now();
    let mut summaries = Routes::default();
    let mut locations = Routes::default();
    let mut resources = Routes::default();
    schedule.pair(
        || contracts(&scope, &mut summaries),
        || mission_locations(&scope, &mut locations),
    )?;
    let pair = start.elapsed();
    mining::collect(&scope, &mut resources)?;
    let mut digest = Digest::default();
    for routes in [summaries, locations, resources] {
        routes.publish(&mut digest)?;
    }
    let digest = digest.finish()?;
    watch.check()?;
    print_line(&format!(
        "language projections schedule={schedule:?} pairMillis={} totalMillis={} sha256={digest}",
        pair.as_millis(),
        start.elapsed().as_millis(),
    ));
    match std::env::var("P4KX_EXPECTED_LANGUAGE_DIGEST") {
        Ok(expected) => assert_eq!(digest, expected, "ordered SDK route receipts"),
        Err(std::env::VarError::NotPresent) => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
