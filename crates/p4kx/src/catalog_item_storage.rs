// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::process::ExitCode;

use anyhow::Result;
use p4kx_export::catalog_queries::equipment::ItemDefinitionSelection;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{CancelToken, EvidenceMode};

use super::query_output::{self, RecordArgs, Rows, StagedJson, VersionedValues};
use crate::cli_provenance::ProvenanceArg;
use crate::json::Unassessed;
use crate::{catalog_input, exit};

pub(super) fn run(args: &RecordArgs, compact: bool, mode: ProvenanceArg) -> Result<ExitCode> {
    query_output::run(
        &args.archive,
        CatalogLanguageSelection::Selected(&[]),
        args.selection(),
        compact,
        mode,
        stage,
    )
}

fn stage(
    session: &CatalogQuerySession<'_>,
    selection: CatalogRecordSelection,
    cancel: &CancelToken,
    output: &mut StagedJson,
    mode: EvidenceMode,
) -> Result<u8> {
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    let selection = ItemDefinitionSelection::Records(selection);
    let mut rows = Rows::start(output)?;
    match mode {
        EvidenceMode::Checked => {
            let summary = parsed
                .visit_item_storage(selection, Some(cancel), |row| rows.push(row))
                .map_err(query_output::visitor_error)?;
            rows.finish(&summary)?;
        }
        EvidenceMode::ValuesOnly => {
            let summary = parsed
                .values_only()
                .visit_item_storage(selection, Some(cancel), |row| {
                    rows.push(&Unassessed::new(row))
                })
                .map_err(query_output::visitor_error)?;
            rows.finish(&VersionedValues::new(summary))?;
        }
    }
    Ok(exit::SUCCESS)
}
