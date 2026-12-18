// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The catalogs of the window over a real Archive; run with `--ignored` when
//! `P4KX_DATA_P4K` names one.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

use p4kx_export::{
    BasetoolCatalogOptions, CatalogFile, Kind, SizeWarning, write_basetool_catalog_file,
};
use p4kx_extraction::{Archive, ArchiveWatch, ProvenanceMode};
use p4kx_gui::{
    BASETOOL_CATALOG_FILE, CatalogExport, CatalogExportOptions, CatalogExportStatus, Language,
    Model,
};
use p4kx_testkit::{real_archive_key, real_archive_path};

type TestResult = Result<(), Box<dyn Error>>;

const EXPORT_TIME_KEY: &[u8] = b"\"exportedAt\":";

/// Returns the decoded JSON of the zstd frame in `file` without the value of its export time.
fn without_export_time(file: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut json = zstd::decode_all(fs::File::open(file)?)?;
    let start = json
        .windows(EXPORT_TIME_KEY.len())
        .position(|window| window == EXPORT_TIME_KEY)
        .ok_or("no export time")?
        + EXPORT_TIME_KEY.len();
    let length = json
        .get(start..)
        .and_then(|rest| rest.iter().position(|byte| matches!(byte, b',' | b'}')))
        .ok_or("no end of the export time")?;
    json.drain(start..start + length);
    Ok(json)
}

fn wait_until(model: &mut Model, done: impl Fn(&Model) -> bool) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(600);
    while !done(model) {
        if Instant::now() > deadline {
            return Err("the window did not settle in time".into());
        }
        std::thread::sleep(Duration::from_millis(10));
        model.poll();
        model.poll_catalog();
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn the_catalog_of_a_real_archive_is_written_with_its_summary() -> TestResult {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("p4kx-catalog.json");
    let mut model = Model::new(Language::BritishEnglish);
    model.set_archive_key(Some(real_archive_key()?));
    model.open(real_archive_path()?, || {});
    wait_until(&mut model, |model| model.browser().is_some())?;

    if !model.start_catalog_with_provenance_mode(
        file.clone(),
        CatalogExportOptions::default(),
        ProvenanceMode::Full,
        || {},
    ) {
        return Err("the catalog did not start".into());
    }
    wait_until(&mut model, |model| {
        model.catalog().is_some_and(|run| !run.is_running())
    })?;
    let Some(CatalogExportStatus::Finished(outcome)) = model.catalog().map(CatalogExport::status)
    else {
        return Err("no summary".into());
    };
    let summary = outcome.summary();

    let makers = summary
        .kind(Kind::Manufacturers)
        .ok_or("no manufacturers")?;
    assert!(makers.count > 50, "many manufacturers: {}", makers.count);
    assert_ne!(
        summary.decompressed_warning(),
        Some(SizeWarning::OverLimit),
        "within the decompressed limit"
    );
    assert_eq!(
        fs::metadata(&file)?.len(),
        summary.size(),
        "the file holds the catalog"
    );
    assert!(
        model.record_export_keeps_dataforge(),
        "DataForge is kept for the next export"
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn the_basetool_catalog_of_a_real_archive_is_the_one_of_the_command() -> TestResult {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join(BASETOOL_CATALOG_FILE);
    let mut model = Model::new(Language::BritishEnglish);
    model.set_archive_key(Some(real_archive_key()?));
    model.open(real_archive_path()?, || {});
    wait_until(&mut model, |model| model.browser().is_some())?;

    if !model.start_basetool_catalog(file.clone(), || {}) {
        return Err("the Basetool catalog did not start".into());
    }
    wait_until(&mut model, |model| {
        model.catalog().is_some_and(|run| !run.is_running())
    })?;
    let Some(CatalogExportStatus::BasetoolFinished(outcome)) =
        model.catalog().map(CatalogExport::status)
    else {
        return Err("no Basetool summary".into());
    };
    let summary = *outcome.summary();
    drop(model);

    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let watch = ArchiveWatch::new(&archive);
    let reference = dir.path().join("command.json.zst");
    let (_, written) = write_basetool_catalog_file(
        &archive,
        &BasetoolCatalogOptions::new(UNIX_EPOCH),
        dir.path(),
        || CatalogFile::create(&reference),
    )?;
    written.commit_if_current(&watch)?;

    assert_eq!(summary.format, "p4kx-basetool-catalog");
    assert_eq!(summary.compressed_bytes, fs::metadata(&file)?.len());
    assert!(
        without_export_time(&file)? == without_export_time(&reference)?,
        "the window writes the catalog of the command apart from the export time"
    );
    Ok(())
}
