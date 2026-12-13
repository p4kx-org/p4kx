// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::Write as _;
use std::process::ExitCode;

use anyhow::Result;
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{ItemDefinitionSelection, visit_item_storage};
use p4kx_extraction::ProvenanceMode;

use super::query_output::{RecordArgs, StagedJson, require_markers};
use crate::{catalog_input, extract::cancel_on_interrupt, key};

pub(crate) fn run(args: &RecordArgs, compact: bool, mode: ProvenanceMode) -> Result<ExitCode> {
    require_markers(mode)?;
    let archive = key::open(&args.archive)?;
    let cancel = cancel_on_interrupt()?;
    let mut output = StagedJson::new(compact)?;
    let newline = if output.compact() { "" } else { "\n" };
    write!(output, "{{\"rows\":[{newline}")?;
    let mut first = true;
    let summary = visit_item_storage::<anyhow::Error>(
        &archive,
        ItemDefinitionSelection::Records(args.selection()),
        Some(&cancel),
        |row| {
            if !first {
                write!(output, ",{newline}")?;
            }
            first = false;
            output.write(row)
        },
    )
    .map_err(|error| match error.downcast::<CatalogError>() {
        Ok(error) => catalog_input::into_anyhow(error),
        Err(error) => error,
    })?;
    write!(output, "{newline}],{newline}\"summary\":")?;
    output.write(&summary)?;
    output.write_all(b"}")?;
    output.publish()
}
