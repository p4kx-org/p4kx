// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::io::stdout;

use p4kx_extraction::{Archive, ArchiveWatch, Checksum, Language, ProvenanceMode};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::super::ReducedError;
use super::super::completeness;
use super::super::record_targets::RecordTargets;
use super::{SHIPS, collect_items};
use crate::catalog_queries::equipment::paints::{PaintCompatibilityStatus, PaintSelection};
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const LIVE_BUILD: &str = "13220821";
const PAINT_RECORD: u32 = 89_995;
const FIRST_SHIP_RECORD: u32 = 104_134;
const SHIP_COUNT: usize = 9;
const EXPECTED_DIGEST: &str = "P4KX_EXPECTED_BASETOOL_PAINT_SHA256";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExactPaintRow {
    item_guid: String,
    ship_guids: Vec<String>,
    item_record_index: u32,
    ship_record_indices: Vec<u32>,
}

#[test]
#[ignore = "installed LIVE: configure the Archive and the retained canonical Paint row digest"]
fn installed_live_atls_sdk_paint_matches_retained_canonical() -> TestResult {
    verify("sdk", read_sdk_paint)
}

#[test]
#[ignore = "installed LIVE: configure the Archive and the retained canonical Paint row digest"]
fn installed_live_atls_reduced_paint_matches_retained_canonical() -> TestResult {
    verify("reduced", read_reduced_paint)
}

fn verify(lane: &str, read: fn(&Archive) -> TestResult<ExactPaintRow>) -> TestResult {
    use std::io::Write as _;

    use sha2::Digest as _;

    let expected =
        env::var(EXPECTED_DIGEST).map_err(|_| "configure the canonical Paint row digest")?;
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("the expected Paint row digest must be SHA-256 hexadecimal".into());
    }
    if env::var("P4KX_NEW_SDK_BUILD")? != LIVE_BUILD {
        return Err("nominate the exact LIVE build for this Paint witness".into());
    }
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let build = archive
        .build()
        .ok_or("the installed Archive lacks a Build")?;
    if build.change_number() != LIVE_BUILD
        || [build.branch(), build.version(), build.build_id()]
            .iter()
            .any(|value| value.trim().is_empty())
    {
        return Err("the installed Archive differs from the nominated LIVE Build".into());
    }
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    let actual = read(&archive);
    watch.check()?;
    let row = actual?;
    if row.item_record_index != PAINT_RECORD
        || row.ship_record_indices.first() != Some(&FIRST_SHIP_RECORD)
        || row.ship_record_indices.len() != SHIP_COUNT
        || row.ship_guids.len() != SHIP_COUNT
    {
        return Err(
            "the Paint or compatible physical Ship census differs from the retained Catalog".into(),
        );
    }
    let digest = Checksum::Sha256(Sha256::digest(serde_json::to_vec(&row)?).into()).hex();
    if !digest.eq_ignore_ascii_case(&expected) {
        return Err(
            "the ordered Paint and Ship identities differ from the retained Catalog".into(),
        );
    }
    writeln!(
        stdout().lock(),
        "LIVE Paint compatibility: lane={lane} build={LIVE_BUILD} record={PAINT_RECORD} ships={SHIP_COUNT} sha256={digest}"
    )?;
    Ok(())
}

fn read_sdk_paint(archive: &Archive) -> TestResult<ExactPaintRow> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
            .with_provenance_mode(ProvenanceMode::MarkersOnly);
    let observed =
        session.read_paint_compatibility(PaintSelection::RecordIndex(PAINT_RECORD), None)?;
    if observed.build.as_ref() != archive.build()
        || observed.status != PaintCompatibilityStatus::Found
        || observed.paint_record_indices.as_slice() != [PAINT_RECORD]
    {
        return Err("the SDK must identify the exact Paint and complete fleet scope".into());
    }
    let paint = observed.row.ok_or("the SDK omitted the exact Paint row")?;
    let origin = paint.item_guid_origin();
    if !origin.source_set_complete()
        || origin.contains_encrypted_source().is_none()
        || !origin.source_uses_refs().is_empty()
    {
        return Err("the exact Paint GUID must retain its original MarkersOnly evidence".into());
    }
    Ok(ExactPaintRow {
        item_guid: paint.item_guid().to_string(),
        ship_guids: paint.ship_guids().map(|guid| guid.to_string()).collect(),
        item_record_index: PAINT_RECORD,
        ship_record_indices: observed.ship_record_indices,
    })
}

fn read_reduced_paint(archive: &Archive) -> TestResult<ExactPaintRow> {
    let scratch = tempfile::tempdir()?;
    let languages = [Language::English, Language::German];
    let session = CatalogQuerySession::open(
        archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?
    .with_provenance_mode(ProvenanceMode::MarkersOnly);
    let parsed = session.parsed(None)?;
    let ship_targets = parsed.with_reduced_ships(None, |snapshot| {
        let sources = snapshot.sources();
        completeness::all_fields(SHIPS, sources.availability(), sources.coverage())?;
        if !sources.dependency_coverage().is_complete() {
            return Err(ReducedError::IncompleteScope(SHIPS));
        }
        let mut targets = RecordTargets::default();
        for ship in snapshot.rows() {
            targets.insert(SHIPS, ship.source())?;
        }
        Ok(targets)
    })??;
    let (_, paints) = collect_items(&parsed, scratch.path(), None, &ship_targets)?;
    let rows: Vec<ExactPaintRow> = serde_json::from_slice(&serde_json::to_vec(&paints)?)?;
    let mut nominated = rows
        .into_iter()
        .filter(|row| row.item_record_index == PAINT_RECORD);
    let exact = nominated
        .next()
        .ok_or("the reduced stage omitted the exact Paint")?;
    if nominated.next().is_some() {
        return Err("the reduced stage returned duplicate physical Paint rows".into());
    }
    Ok(exact)
}
