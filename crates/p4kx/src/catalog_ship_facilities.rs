// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use p4kx_export::catalog_queries::equipment::read_ship_facility_placements;
use p4kx_extraction::ProvenanceMode;

use super::query_output::{StagedJson, require_markers};
use crate::{catalog_input, extract::cancel_on_interrupt, key};

#[derive(Debug, Args)]
pub(crate) struct ShipArgs {
    /// Path of the Data.p4k Archive.
    archive: PathBuf,
    /// Physical Ship Record index in this archive.
    #[arg(long)]
    record_index: u32,
}

pub(crate) fn run(args: &ShipArgs, compact: bool, mode: ProvenanceMode) -> Result<ExitCode> {
    require_markers(mode)?;
    let archive = key::open(&args.archive)?;
    let cancel = cancel_on_interrupt()?;
    let snapshot = read_ship_facility_placements(&archive, args.record_index, Some(&cancel))
        .map_err(catalog_input::into_anyhow)?;
    let mut output = StagedJson::new(compact)?;
    output.write(&snapshot)?;
    output.publish()
}
