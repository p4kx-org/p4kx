// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The reduced Basetool catalog of the window driven headless: the written file against the
//! producer of `p4kx catalog basetool`, the shared DataForge, cancel, refusal and file names.

use crate::cataloging;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, UNIX_EPOCH};

use cataloging::{TestResult, building, ended, files_in, makers, opened, unreadable};
use p4kx_export::{BasetoolCatalogOptions, CatalogFile, write_basetool_catalog_file};
use p4kx_extraction::{Archive, ArchiveWatch};
use p4kx_gui::{BASETOOL_CATALOG_FILE, Browser, CatalogExportStatus, CatalogProfile, Model};
use serde_json::Value;

const PRECEDING: &[u8] = b"previous Basetool catalog";

/// Writes the catalog of the Archive at `archive` with the producer of the command line.
fn written_by_the_command(archive: &Path, out: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let archive = Archive::open(archive)?;
    let watch = ArchiveWatch::new(&archive);
    let scratch = out.parent().ok_or("no folder")?;
    let (_, file) = write_basetool_catalog_file(
        &archive,
        &BasetoolCatalogOptions::new(UNIX_EPOCH),
        scratch,
        || CatalogFile::create(out),
    )?;
    file.commit_if_current(&watch)?;
    Ok(fs::read(out)?)
}

/// Decodes the single zstd frame and drops the export time.
fn without_time(frame: &[u8]) -> Result<Value, Box<dyn Error>> {
    let mut json: Value = serde_json::from_slice(&zstd::decode_all(frame)?)?;
    json.pointer_mut("/catalog/source")
        .and_then(Value::as_object_mut)
        .ok_or("no source")?
        .remove("exportedAt")
        .ok_or("no export time")?;
    Ok(json)
}

fn dataforge_reads(model: &Model) -> Option<usize> {
    model.browser().map(Browser::dataforge_reads)
}

#[test]
fn the_window_writes_the_file_of_the_command_and_reports_its_summary() -> TestResult {
    let (dir, mut model, out) = opened(&makers())?;
    let file = out.join(BASETOOL_CATALOG_FILE);
    fs::write(&file, PRECEDING)?;

    assert!(model.start_basetool_catalog(file.clone(), || {}), "started");
    assert_eq!(
        model.catalog().map(p4kx_gui::CatalogExport::profile),
        Some(CatalogProfile::Basetool),
        "the job names its catalog"
    );
    let CatalogExportStatus::BasetoolFinished(outcome) = ended(&mut model)? else {
        return Err("no Basetool summary".into());
    };
    let summary = outcome.summary();
    let frame = fs::read(&file)?;
    let decoded = zstd::decode_all(frame.as_slice())?;

    assert_eq!(outcome.file(), file, "the chosen file");
    assert_eq!(summary.format, "p4kx-basetool-catalog");
    assert_eq!(summary.format_version, 1);
    assert_eq!(summary.compressed_bytes, u64::try_from(frame.len())?);
    assert_eq!(summary.decoded_bytes, u64::try_from(decoded.len())?);
    let reference = dir.path().join("command.json.zst");
    assert!(
        without_time(&frame)?
            == without_time(&written_by_the_command(
                &dir.path().join("Data.p4k"),
                &reference
            )?)?,
        "the same catalog as the command apart from the export time"
    );
    assert_eq!(
        files_in(&out)?,
        [BASETOOL_CATALOG_FILE],
        "the file replaced, no temporary or spool file left"
    );
    Ok(())
}

#[test]
fn the_dataforge_read_for_another_catalog_is_reused() -> TestResult {
    let (_dir, mut model, out) = opened(&makers())?;

    model.start_catalog(out.join("p4kx-catalog.json"), || {});
    let first = matches!(ended(&mut model)?, CatalogExportStatus::Finished(_));
    model.close_catalog();
    model.start_basetool_catalog(out.join(BASETOOL_CATALOG_FILE), || {});
    let second = matches!(ended(&mut model)?, CatalogExportStatus::BasetoolFinished(_));

    assert!(first && second, "both catalogs are written");
    assert_eq!(
        dataforge_reads(&model),
        Some(1),
        "DataForge read once for both"
    );
    Ok(())
}

#[test]
fn cancelling_while_the_catalog_is_built_keeps_the_existing_file() -> TestResult {
    const DEADLINE: Duration = Duration::from_secs(5);
    let (_dir, mut model, out) = opened(&makers())?;
    let file = out.join(BASETOOL_CATALOG_FILE);
    fs::write(&file, PRECEDING)?;
    let hold = model.hold_catalog();

    let (wake, worker) = mpsc::channel::<()>();
    model.start_basetool_catalog(file.clone(), move || wake.send(()).expect("wake receiver"));
    building(&mut model)?;
    let available = model.catalog_available();
    let other = model.start_catalog(out.join("other.json"), || {});
    model.cancel_catalog();
    assert!(
        model.poll_catalog(),
        "cancel ends a blocked build on the next poll"
    );
    let cancelled = matches!(ended(&mut model)?, CatalogExportStatus::Cancelled);
    model.close_catalog();
    assert!(model.catalog_available());
    assert_eq!(fs::read(&file)?, PRECEDING);
    fs::write(&file, "replacement")?;
    drop(hold);
    assert_eq!(
        worker.recv_timeout(DEADLINE),
        Err(RecvTimeoutError::Disconnected)
    );

    assert!(cancelled, "cancelled");
    assert!(!available && !other, "no second catalog while one runs");
    assert_eq!(fs::read(&file)?, b"replacement", "no late overwrite");
    assert_eq!(files_in(&out)?, [BASETOOL_CATALOG_FILE], "no partial file");
    Ok(())
}

#[test]
fn a_failed_check_refuses_the_catalog_with_its_reason_and_keeps_the_file() -> TestResult {
    let (_dir, mut model, out) = opened(&unreadable())?;
    let file = out.join(BASETOOL_CATALOG_FILE);
    fs::write(&file, PRECEDING)?;

    model.start_basetool_catalog(file.clone(), || {});
    let CatalogExportStatus::Refused(reason) = ended(&mut model)? else {
        return Err("no refusal".into());
    };

    assert_eq!(
        reason, "the selected data is incomplete at definitions.blueprints",
        "the check the producer names"
    );
    assert_eq!(fs::read(&file)?, PRECEDING, "the file is untouched");
    assert_eq!(files_in(&out)?, [BASETOOL_CATALOG_FILE], "no partial file");
    Ok(())
}

#[test]
fn a_name_without_json_zst_starts_nothing_and_a_zst_name_gets_json() -> TestResult {
    let (_dir, mut model, out) = opened(&makers())?;
    let plain = out.join("catalog.json");
    fs::write(&plain, PRECEDING)?;

    let refused = model.start_basetool_catalog(plain.clone(), || {});
    let status = model.catalog().map(p4kx_gui::CatalogExport::status);
    let explained = matches!(status, Some(CatalogExportStatus::NotJsonZst));
    model.close_catalog();
    model.start_basetool_catalog(out.join("short.zst"), || {});
    let written = ended(&mut model)?;
    let normalised = matches!(
        written,
        CatalogExportStatus::BasetoolFinished(outcome)
            if outcome.file() == out.join("short.json.zst")
    );

    assert!(!refused, "nothing starts");
    assert!(explained, "the window explains the name");
    assert_eq!(fs::read(&plain)?, PRECEDING, "the file is untouched");
    assert!(normalised, "foo.zst becomes foo.json.zst");
    assert_eq!(files_in(&out)?, ["catalog.json", "short.json.zst"]);
    Ok(())
}

#[test]
fn the_open_archive_is_refused_as_the_basetool_file() -> TestResult {
    let (dir, mut model, _) = opened(&makers())?;
    let archive = dir.path().join("Data.p4k");
    let before = fs::read(&archive)?;

    let started = model.start_basetool_catalog(archive.clone(), || {});
    let status = model.catalog().map(p4kx_gui::CatalogExport::status);

    assert!(!started, "nothing starts");
    assert!(matches!(status, Some(CatalogExportStatus::IsArchive)));
    assert_eq!(fs::read(&archive)?, before, "the Archive is untouched");
    Ok(())
}
