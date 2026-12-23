// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::process::ExitCode;

use anyhow::Result;
use p4kx_export::catalog_queries::equipment::{ItemDefinitionSelection, visit_item_storage};
use p4kx_extraction::ProvenanceMode;

use super::query_output::{self, RecordArgs, Rows, StagedJson};
use crate::{extract, key};

pub(crate) fn run(args: &RecordArgs, compact: bool, mode: ProvenanceMode) -> Result<ExitCode> {
    query_output::require_markers(mode)?;
    let archive = key::open(&args.archive)?;
    let cancel = extract::cancel_on_interrupt()?;
    let mut output = StagedJson::new(compact)?;
    let mut rows = Rows::start(&mut output)?;
    let summary = visit_item_storage::<anyhow::Error>(
        &archive,
        ItemDefinitionSelection::Records(args.selection()),
        Some(&cancel),
        |row| rows.push(row),
    )
    .map_err(query_output::visitor_error)?;
    rows.finish(&summary)?;
    output.publish()
}
