// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, BufWriter};
use std::process::ExitCode;

use anyhow::Result;
use p4kx_assembly::character::{CHF_SIZE, Chf, ChfChange, ChfObservedChange, NameTable};
use p4kx_extraction::{Assessment, EvidenceStatus, ProvenanceMode};
use serde::Serialize;
use thiserror::Error;

use crate::chf::{read_capped, read_capped_observed, read_chf};
use crate::chf_diff_origins::{DiffFieldOrigins, DiffOrigins, Projection};
use crate::chf_names;
use crate::cli::{ChfDiffArgs, ChfDiffFormat};
use crate::cli_provenance::ProvenanceArg;
use crate::compare::finish;
use crate::json::{self, QueryOrigins};
use crate::{chf_diff_text, chf_diff_text_output};

#[derive(Serialize)]
struct Report<'a> {
    a: String,
    b: String,
    identical: bool,
    changes: Vec<ChangeJson<'a>>,
    #[serde(flatten)]
    origins: Assessment<QueryOrigins>,
}

#[derive(Serialize)]
struct ChangeJson<'a> {
    path: &'a str,
    raw_path: &'a str,
    old: Option<&'a str>,
    new: Option<&'a str>,
}

#[derive(Debug, Error)]
#[error("--origin-stderr and --origin-out require text comparison output")]
pub(crate) struct TextOriginsNeedText;

/// Runs `p4kx chf diff`.
pub(crate) fn run(args: &ChfDiffArgs, as_json: bool, mode: ProvenanceArg) -> Result<ExitCode> {
    let with_origin = args.origin_stderr || args.origin_out.is_some();
    let json = as_json || args.format == ChfDiffFormat::Json;
    if json {
        if with_origin {
            return Err(TextOriginsNeedText.into());
        }
        if mode != ProvenanceArg::ValuesOnly {
            let comparison = observed_comparison(args, Projection::Json, mode.checked()?)?;
            let origins = comparison.origins;
            return report(
                args,
                comparison.changes.iter().map(ChfObservedChange::change),
                Assessment::Checked(QueryOrigins::from_inventory(
                    origins.field_origins,
                    origins.provenance,
                )),
            );
        }
    }
    if with_origin {
        mode.checked()?;
        let comparison = observed_comparison(args, Projection::Text, ProvenanceMode::Full)?;
        chf_diff_text_output::write(args, &comparison.changes, &comparison.origins)?;
        return finish(Ok(()), !comparison.changes.is_empty());
    }
    let old = read_chf(
        &args.a,
        &read_capped(&args.a, CHF_SIZE as u64)?,
        Chf::inspect,
    )?;
    let new = read_chf(
        &args.b,
        &read_capped(&args.b, CHF_SIZE as u64)?,
        Chf::inspect,
    )?;
    let names =
        chf_names::names_for_all(args.archive.as_deref(), &[&old.character, &new.character])?;
    let changes = old.diff(&new, &names);
    if json {
        return report(
            args,
            changes.iter(),
            Assessment::Skipped {
                evidence: EvidenceStatus::Unassessed,
            },
        );
    }
    let mut out = BufWriter::new(io::stdout().lock());
    finish(
        chf_diff_text::write(&mut out, &changes, |_| Ok(())),
        !changes.is_empty(),
    )
}

struct ObservedComparison {
    changes: Vec<ChfObservedChange>,
    origins: DiffFieldOrigins,
}

fn observed_comparison(
    args: &ChfDiffArgs,
    projection: Projection,
    mode: ProvenanceMode,
) -> Result<ObservedComparison> {
    let (old, new, origins) = {
        let before = read_capped_observed(&args.a, CHF_SIZE as u64)?;
        let old = read_chf(&args.a, before.bytes(), Chf::inspect)?;
        let after = read_capped_observed(&args.b, CHF_SIZE as u64)?;
        let new = read_chf(&args.b, after.bytes(), Chf::inspect)?;
        (old, new, DiffOrigins::new(&before, &after, mode)?)
    };
    let names = args
        .archive
        .as_deref()
        .map(|path| {
            chf_names::observed_all(path, &[&old.character, &new.character], origins.uses())
        })
        .transpose()?;
    let builtin = NameTable::builtin();
    let table = names
        .as_ref()
        .map_or(&builtin, chf_names::ObservedNames::table);
    let changes = old.diff_observed(&new, table);
    let origins = origins.project(&changes, names.as_ref(), projection)?;
    Ok(ObservedComparison { changes, origins })
}

fn report<'a>(
    args: &ChfDiffArgs,
    changes: impl ExactSizeIterator<Item = &'a ChfChange>,
    origins: Assessment<QueryOrigins>,
) -> Result<ExitCode> {
    let report = Report {
        a: json::path(&args.a),
        b: json::path(&args.b),
        identical: changes.len() == 0,
        changes: changes
            .map(|change| ChangeJson {
                path: &change.path,
                raw_path: &change.raw_path,
                old: change.old.as_deref(),
                new: change.new.as_deref(),
            })
            .collect(),
        origins,
    };
    finish(json::print(&report), !report.identical)
}
