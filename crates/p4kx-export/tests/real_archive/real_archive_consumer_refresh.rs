// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, ProvenanceMode};
use p4kx_extraction::{Archive, ArchiveKey, ArchiveWatch, Build, CancelToken, Language};

use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_verification::print_line;

#[path = "consumer_refresh_receipt.rs"]
mod receipt;
#[path = "consumer_refresh_routes.rs"]
mod routes;

use receipt::{Digest, ReadScope};

const CACHE_FORMAT_VERSION: u8 = 1;

struct Input {
    path: PathBuf,
    change: String,
}

struct Generation {
    watch: ArchiveWatch,
    digest: String,
}

#[test]
#[ignore = "installed Archives: configure two exact Builds, stored key and private scratch"]
fn installed_consumer_refresh_marker_workload() -> TestResult {
    let source = Input::read("P4KX_DATA_P4K", "P4KX_NEW_SDK_BUILD")?;
    let changed = Input::read(
        "P4KX_CONSUMER_REFRESH_CHANGED_ARCHIVE",
        "P4KX_CONSUMER_REFRESH_CHANGED_BUILD",
    )?;
    if source.path == changed.path || source.change == changed.change {
        return Err("select distinct physical Archives and Build change numbers".into());
    }
    let scratch = scratch_directory()?;
    let cache = scratch.path().join("consumer-cache.sha256");
    let key = p4kx_testkit::real_archive_key().map_err(|_| "configure the stored Archive key")?;
    refresh(&source, &key, &cache, "cold", None)?;
    let accepted = refresh(&changed, &key, &cache, "changedBuild", None)?;
    verify_recovery(&changed, &key, &cache, &accepted.digest)?;
    let warm = Instant::now();
    accepted
        .watch
        .check()
        .map_err(|_| "verify the warm Archive stamp")?;
    receipt::verify_cache(&cache, &accepted.digest)?;
    print_line(&format!(
        "consumer refresh phase=warm elapsedMillis={} cacheDigest={}",
        warm.elapsed().as_millis(),
        accepted.digest
    ));
    Ok(())
}

#[test]
#[ignore = "installed Archive: configure one exact Build, stored key and private scratch"]
fn installed_consumer_single_build_marker_workload() -> TestResult {
    let source = Input::read("P4KX_DATA_P4K", "P4KX_NEW_SDK_BUILD")?;
    let scratch = scratch_directory()?;
    let cache = scratch.path().join("consumer-cache.sha256");
    let key = p4kx_testkit::real_archive_key().map_err(|_| "configure the stored Archive key")?;
    refresh(&source, &key, &cache, "cold", None)?;
    Ok(())
}

fn scratch_directory() -> TestResult<tempfile::TempDir> {
    let path = env::var_os("P4KX_CONSUMER_REFRESH_SCRATCH")
        .map(PathBuf::from)
        .ok_or("configure the isolated consumer scratch directory")?;
    if !path.is_absolute() {
        return Err("the consumer scratch directory must be absolute".into());
    }
    tempfile::tempdir_in(path).map_err(|_| "open the isolated consumer scratch directory".into())
}

impl Input {
    fn read(path_variable: &str, build_variable: &str) -> TestResult<Self> {
        let path = env::var_os(path_variable).ok_or("configure the required physical Archive")?;
        let path = PathBuf::from(path)
            .canonicalize()
            .map_err(|_| "resolve the configured Archive")?;
        let change = env::var(build_variable).map_err(|_| "configure the expected Build change")?;
        if change.is_empty() || !change.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("the Build change must be a nonempty decimal".into());
        }
        Ok(Self { path, change })
    }
}

fn refresh(
    input: &Input,
    key: &ArchiveKey,
    cache: &Path,
    phase: &str,
    cancel: Option<&CancelToken>,
) -> TestResult<Generation> {
    checkpoint(cancel)?;
    let clock = Instant::now();
    print_line(&format!("consumer refresh phase={phase} begin"));
    let archive = Archive::open_with_key(&input.path, Some(key.clone()))
        .map_err(|_| "open the selected original Archive")?;
    let watch = ArchiveWatch::new(&archive);
    watch
        .check()
        .map_err(|_| "verify the original Archive stamp")?;
    let build = archive
        .build()
        .ok_or("the selected Archive lacks a Build")?;
    if build.change_number() != input.change || build.build_id().is_empty() {
        return Err("the selected Archive differs from the nominated Build".into());
    }
    let (digest, demand) = read_workload(&archive, build, cancel, phase, clock)?;

    watch
        .check()
        .map_err(|_| "verify the Archive before cache publication")?;
    checkpoint(cancel)?;
    receipt::publish_cache(cache, &digest)?;
    print_line(&format!(
        "consumer refresh phase={phase} build={} elapsedMillis={} cacheDigest={digest}",
        input.change,
        clock.elapsed().saturating_sub(demand).as_millis()
    ));
    Ok(Generation { watch, digest })
}

fn read_workload(
    archive: &Archive,
    build: &Build,
    cancel: Option<&CancelToken>,
    phase: &str,
    opened: Instant,
) -> TestResult<(String, Duration)> {
    let languages = [Language::English];
    let session = CatalogQuerySession::open(
        archive,
        CatalogLanguageSelection::Selected(&languages),
        cancel,
    )?
    .with_provenance_mode(ProvenanceMode::MarkersOnly);
    let parsed = session.parsed(cancel)?;
    let scope = ReadScope {
        parsed: &parsed,
        build,
        cancel,
    };
    let mut capture = Digest::default();
    capture.frame(&(
        CACHE_FORMAT_VERSION,
        build.change_number(),
        build.build_id(),
        Language::English.code(),
    ))?;
    print_line(&format!(
        "consumer refresh phase={phase} parsedMillis={}",
        opened.elapsed().as_millis(),
    ));
    let anchor = routes::collect(&scope, &mut capture)?;
    let demand = Instant::now();
    routes::verify_on_demand(&scope, &anchor)?;
    let demand = demand.elapsed();
    print_line(&format!(
        "consumer refresh phase={phase} onDemandMillis={}",
        demand.as_millis()
    ));
    Ok((capture.finish()?, demand))
}

fn checkpoint(cancel: Option<&CancelToken>) -> TestResult {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(CatalogError::Cancelled.into());
    }
    Ok(())
}

fn verify_recovery(input: &Input, key: &ArchiveKey, cache: &Path, digest: &str) -> TestResult {
    let cancel = CancelToken::default();
    cancel.cancel();
    let result = refresh(input, key, cache, "cancelled", Some(&cancel));
    if !matches!(
        result, Err(error) if matches!(error.downcast_ref::<CatalogError>(), Some(CatalogError::Cancelled))
    ) {
        return Err("a pre-cancelled refresh must return the cancellation error".into());
    }
    receipt::verify_cache(cache, digest)?;
    let invalid = Input {
        path: input.path.join("Data.p4k"),
        change: input.change.clone(),
    };
    if refresh(&invalid, key, cache, "inputFailure", None).is_ok() {
        return Err("an unreadable Archive must refuse a replacement cache".into());
    }
    receipt::verify_cache(cache, digest)?;
    print_line("consumer refresh retained the last cache after cancellation and input failure");
    Ok(())
}
