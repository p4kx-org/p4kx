// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, with_board_candidates};
use p4kx_extraction::{Language, ProvenanceMode};

use super::query_output::{RecordArgs, StagedJson, require_markers};
use crate::{catalog_input, extract::cancel_on_interrupt, key};

#[derive(Debug, Args)]
pub(crate) struct BoardArgs {
    #[command(flatten)]
    records: RecordArgs,
    /// Select a language by code or archive folder. Repeat for multiple languages. Defaults to all available languages.
    #[arg(long, alias = "lang", value_name = "LANGUAGE")]
    language: Vec<Language>,
}

pub(crate) fn run(args: &BoardArgs, compact: bool, mode: ProvenanceMode) -> Result<ExitCode> {
    require_markers(mode)?;
    let languages = if args.language.is_empty() {
        CatalogLanguageSelection::AllAvailable
    } else {
        CatalogLanguageSelection::Selected(&args.language)
    };
    let archive = key::open(&args.records.archive)?;
    let cancel = cancel_on_interrupt()?;
    let mut output = StagedJson::new(compact)?;
    with_board_candidates(
        &archive,
        args.records.selection(),
        languages,
        Some(&cancel),
        |snapshot| output.write(&snapshot),
    )
    .map_err(catalog_input::into_anyhow)??;
    output.publish()
}
