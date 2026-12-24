// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{CancelToken, EvidenceMode};

use super::query_output::{self, StagedJson, VersionedValues};
use crate::cli_provenance::ProvenanceArg;
use crate::{catalog_input, exit};

#[derive(Debug, Args)]
pub(crate) struct ShipArgs {
    /// Path of the Data.p4k Archive.
    archive: PathBuf,
    /// Physical Ship Record index in this archive.
    #[arg(long)]
    record_index: u32,
}

pub(super) fn run(args: &ShipArgs, compact: bool, mode: ProvenanceArg) -> Result<ExitCode> {
    query_output::run(
        &args.archive,
        CatalogLanguageSelection::Selected(&[]),
        args.record_index,
        compact,
        mode,
        stage,
    )
}

fn stage(
    session: &CatalogQuerySession<'_>,
    record_index: u32,
    cancel: &CancelToken,
    output: &mut StagedJson,
    mode: EvidenceMode,
) -> Result<u8> {
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    match mode {
        EvidenceMode::Checked => {
            let snapshot = parsed
                .read_ship_facility_placements(record_index, Some(cancel))
                .map_err(catalog_input::into_anyhow)?;
            output.write(&snapshot)?;
        }
        EvidenceMode::ValuesOnly => {
            let snapshot = parsed
                .values_only()
                .read_ship_facility_placements(record_index, Some(cancel))
                .map_err(catalog_input::into_anyhow)?;
            output.write(&VersionedValues::new(snapshot))?;
        }
    }
    Ok(exit::SUCCESS)
}
