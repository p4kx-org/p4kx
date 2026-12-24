// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use p4kx_extraction::bank::RawBankExtraction;
use p4kx_extraction::bank_wem_evidence::{BankWemRead, BankWemReadMode};
use p4kx_extraction::{
    Archive, Assessment, Bank, BankExtraction, ConversionError, MediaClass, OriginArtifactDigest,
    WemFormat,
};
use serde::Serialize;

use crate::cli::{BnkAction, BnkArgs, BnkFormat, BnkSource};
use crate::cli_provenance::ProvenanceArg;
use crate::{bnk_objects, exit, json};

#[path = "bnk_list_evidence.rs"]
mod list_evidence;

const UNKNOWN: &str = "unknown";

#[derive(Serialize)]
struct ListJson<'a> {
    soundbank: &'a str,
    version: u32,
    bank_id: u32,
    wems: Vec<WemJson>,
    #[serde(flatten)]
    origins: Assessment<json::QueryOrigins>,
}

#[derive(Serialize)]
struct WemJson {
    id: u32,
    size: u64,
    class: &'static str,
    codec: Option<&'static str>,
    codec_name: Option<String>,
    sample_count: Option<u64>,
    duration_seconds: Option<f64>,
    prefetch: bool,
    error: Option<String>,
    #[serde(skip)]
    media: MediaClass,
}

#[derive(Serialize)]
struct ExtractJson<'a> {
    soundbank: &'a str,
    target: String,
    format: &'static str,
    extracted: Vec<WrittenJson<'a>>,
    failed: Vec<FailedJson>,
}

#[derive(Serialize)]
struct WrittenJson<'a> {
    id: u32,
    file: String,
    size: u64,
    prefetch: bool,
    #[serde(rename = "originReceipt", skip_serializing_if = "Option::is_none")]
    origin_receipt: Option<String>,
    #[serde(
        rename = "originReceiptDigest",
        skip_serializing_if = "Option::is_none"
    )]
    origin_receipt_digest: Option<&'a OriginArtifactDigest>,
    #[serde(rename = "originReceiptErrors", skip_serializing_if = "Vec::is_empty")]
    origin_receipt_errors: Vec<String>,
}

#[derive(Serialize)]
struct FailedJson {
    id: u32,
    error: String,
}

/// Runs a `p4kx bnk` subcommand.
pub(crate) fn run(args: &BnkArgs, as_json: bool, mode: ProvenanceArg) -> Result<ExitCode> {
    match &args.action {
        BnkAction::List(source) => {
            if as_json {
                let bank = if mode == ProvenanceArg::ValuesOnly {
                    open(source)?
                } else {
                    open_observed(source)?
                };
                list_json(&bank, mode)?;
            } else {
                list(&open(source)?)?;
            }
            Ok(ExitCode::from(exit::SUCCESS))
        }
        BnkAction::Objects(objects) => bnk_objects::run(objects, as_json, mode),
        BnkAction::Extract {
            source,
            out,
            format,
        } => {
            mode.checked()?;
            let bank = match format {
                BnkFormat::Wem => open_observed(source)?,
                BnkFormat::Wav | BnkFormat::Ogg => open(source)?,
            };
            extract(&bank, out, *format, as_json)
        }
    }
}

pub(crate) fn open(source: &BnkSource) -> Result<Bank> {
    open_with(source, Bank::from_archive, Bank::from_file)
}

pub(crate) fn open_observed(source: &BnkSource) -> Result<Bank> {
    open_with(
        source,
        Bank::from_archive_observed,
        Bank::from_file_observed,
    )
}

fn open_with(
    source: &BnkSource,
    archive: fn(&Archive, &str) -> Result<Bank, ConversionError>,
    file: fn(&Path) -> Result<Bank, ConversionError>,
) -> Result<Bank> {
    Ok(match &source.entry {
        Some(entry) => archive(&crate::key::open(&source.path)?, entry)?,
        None => file(&source.path)?,
    })
}

fn describe(read: &BankWemRead<'_>) -> WemJson {
    let wem = read.media();
    let class = read.class();
    let mut json = WemJson {
        id: wem.id(),
        size: wem.bytes().len() as u64,
        class: class.name(),
        codec: None,
        codec_name: None,
        sample_count: None,
        duration_seconds: None,
        prefetch: read.is_prefetch(),
        error: read.error().map(ToString::to_string),
        media: class,
    };
    if let Some(parsed) = read.parsed() {
        json.codec = Some(parsed.codec().id());
        json.codec_name = Some(parsed.codec().to_string());
        json.sample_count = parsed.sample_count();
        json.duration_seconds = parsed.duration().map(|duration| duration.as_secs_f64());
    }
    json
}

fn list_json(bank: &Bank, mode: ProvenanceArg) -> Result<()> {
    let soundbank = bank.soundbank();
    let (wems, origins) = mode.project(
        || wem_list(bank),
        |mode| {
            let listing = list_evidence::list(bank, mode)?;
            Ok((
                listing.wems,
                json::QueryOrigins::from_inventory(listing.field_origins, listing.provenance),
            ))
        },
    )?;
    json::print(&ListJson {
        soundbank: bank.name(),
        version: soundbank.header().version,
        bank_id: soundbank.header().id,
        wems,
        origins,
    })?;
    Ok(())
}

fn wem_list(bank: &Bank) -> Vec<WemJson> {
    bank.soundbank()
        .wems()
        .map(|wem| describe(&BankWemRead::read(wem, BankWemReadMode::SoundCandidates)))
        .collect()
}

fn list(bank: &Bank) -> Result<()> {
    let soundbank = bank.soundbank();
    let wems = wem_list(bank);
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(out, "Soundbank:   {}", bank.name())?;
    writeln!(out, "Version:     {}", soundbank.header().version)?;
    writeln!(out, "Bank ID:     {}", soundbank.header().id)?;
    writeln!(out, "WEMs:        {}", wems.len())?;
    if !wems.is_empty() {
        writeln!(out)?;
        writeln!(
            out,
            "{:>10}  {:<13}  {:<16}  {:>10}",
            "ID", "Class", "Codec", "Duration"
        )?;
    }
    for wem in &wems {
        let codec = match &wem.codec_name {
            Some(name) => name,
            None if wem.prefetch => "prefetch",
            None if wem.media.is_non_sound() => "-",
            None => "invalid",
        };
        let duration = wem
            .duration_seconds
            .map_or_else(|| UNKNOWN.to_owned(), |seconds| format!("{seconds:.3} s"));
        write!(
            out,
            "{:>10}  {:<13}  {codec:<16}  {duration:>10}",
            wem.id, wem.media
        )?;
        if let Some(error) = wem.error.as_ref() {
            write!(out, "  {error}")?;
        }
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}

fn extract(bank: &Bank, out: &Path, format: BnkFormat, as_json: bool) -> Result<ExitCode> {
    let format = match format {
        BnkFormat::Wem => WemFormat::Wem,
        BnkFormat::Wav => WemFormat::Wav,
        BnkFormat::Ogg => WemFormat::Ogg,
    };
    let raw;
    let converted;
    let (extraction, origins) = if format == WemFormat::Wem {
        raw = bank.extract_raw_wems_with_origins(out)?;
        (&raw.extraction, Some(&raw))
    } else {
        converted = bank.extract_wems(out, format)?;
        (&converted, None)
    };
    let total = extraction.written.len() + extraction.failures.len();
    if as_json {
        json::print(&extract_json(bank, out, format, extraction, origins))?;
    } else {
        let mut stderr = io::stderr().lock();
        for failure in &extraction.failures {
            writeln!(stderr, "error: {}", chain(&failure.error))?;
        }
        if let Some(origins) = origins {
            for written in &extraction.written {
                if let Some(publication) = origins.publication(written.id) {
                    for error in &publication.errors {
                        writeln!(stderr, "error: {}", chain(error))?;
                    }
                }
            }
        }
        let prefetched = extraction
            .written
            .iter()
            .filter(|written| written.prefetch)
            .count();
        let mut stdout = io::stdout().lock();
        write!(
            stdout,
            "extracted {} of {total} WEMs from {} into {}",
            extraction.written.len(),
            bank.name(),
            out.display()
        )?;
        if prefetched > 0 {
            write!(
                stdout,
                "; {prefetched} of them only the prefetched start of a streamed WEM"
            )?;
        }
        writeln!(stdout)?;
    }
    let failed = !extraction.failures.is_empty()
        || origins.is_some_and(RawBankExtraction::has_publication_failures);
    Ok(ExitCode::from(if failed {
        exit::PARTIAL_FAILURE
    } else {
        exit::SUCCESS
    }))
}

fn extract_json<'a>(
    bank: &'a Bank,
    out: &Path,
    format: WemFormat,
    extraction: &BankExtraction,
    origins: Option<&'a RawBankExtraction>,
) -> ExtractJson<'a> {
    ExtractJson {
        soundbank: bank.name(),
        target: json::path(out),
        format: format.extension(),
        extracted: extraction
            .written
            .iter()
            .map(|written| {
                let publication = origins.and_then(|origin| origin.publication(written.id));
                let receipt = publication.and_then(|publication| publication.receipt.as_ref());
                WrittenJson {
                    id: written.id,
                    file: json::path(&written.path),
                    size: written.size,
                    prefetch: written.prefetch,
                    origin_receipt: receipt.map(|receipt| json::path(&receipt.name)),
                    origin_receipt_digest: receipt.map(|receipt| &receipt.digest),
                    origin_receipt_errors: publication.map_or_else(Vec::new, |publication| {
                        publication
                            .errors
                            .iter()
                            .map(|error| chain(error))
                            .collect()
                    }),
                }
            })
            .collect(),
        failed: extraction
            .failures
            .iter()
            .map(|failure| FailedJson {
                id: failure.id,
                error: chain(&failure.error),
            })
            .collect(),
    }
}

fn chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = String::new();
    let mut current = Some(error);
    while let Some(error) = current {
        if !text.is_empty() {
            text.push_str(": ");
        }
        text.push_str(&error.to_string());
        current = error.source();
    }
    text
}
