// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};

const QUERY_PROVENANCE_HELP: &str = "This query supports --provenance markers-only (default) and \
    --provenance values-only (unassessed). Full provenance is unavailable.";

/// Arguments of `p4kx catalog`.
#[derive(Debug, Args)]
pub(crate) struct CatalogArgs {
    /// Selects a named catalog export or prints the catalog schema.
    #[command(subcommand)]
    pub(crate) command: Option<CatalogCommand>,
    /// Path of the Data.p4k Archive.
    #[arg(required = true)]
    pub(crate) archive: Option<PathBuf>,
    /// The catalog file to replace. A `.zst` name writes one zstd frame with the content size.
    /// A `.gz` name is refused. Other names write plain JSON.
    #[arg(long, value_name = "FILE", required = true)]
    pub(crate) out: Option<PathBuf>,
    /// Sets the compression level from 1 to 22 for a `.zst` output. Defaults to 19.
    #[arg(long, value_name = "LEVEL", value_parser = clap::value_parser!(i32).range(1..=22))]
    pub(crate) zstd_level: Option<i32>,
    /// Selects Records by record path using the Filter rules of `p4kx search`. Filtered kinds are
    /// marked partial. The global `tags` and `shopInventories` kinds remain complete.
    #[arg(long, value_name = "FILTER")]
    pub(crate) filter: Option<String>,
    /// Writes an explicitly marked diagnostic catalog even when selected source data could not
    /// be read or projected; an incomplete result still exits with status 1.
    #[arg(long)]
    pub(crate) diagnostic_partial: bool,

    /// Prints each export phase on its own stderr line, including when redirected.
    #[arg(long)]
    pub(crate) progress_phases: bool,
    /// The export time the catalog states, in seconds since 1970-01-01 UTC; defaults to the
    /// current time.
    #[arg(long, env = "SOURCE_DATE_EPOCH", value_name = "SECONDS")]
    pub(crate) exported_at: Option<u64>,
}

/// The subcommands of `p4kx catalog`.
#[derive(Debug, Subcommand)]
pub(crate) enum CatalogCommand {
    /// Prints static board candidates and their shared contract summaries as JSON.
    #[command(after_help = QUERY_PROVENANCE_HELP)]
    BoardCandidates(crate::catalog::query_output::LocalizedRecordArgs),
    /// Prints item mass, occupancy, linked storage and Tag ancestry as JSON.
    #[command(after_help = QUERY_PROVENANCE_HELP)]
    ItemStorage(crate::catalog::query_output::RecordArgs),
    /// Prints physical Item identities, fit fields and localized names.
    #[command(after_help = QUERY_PROVENANCE_HELP)]
    PartIndex(crate::catalog::query_output::LocalizedRecordArgs),
    /// Prints one ship's mounted and interior facility placements and their coverage as JSON.
    #[command(after_help = QUERY_PROVENANCE_HELP)]
    ShipFacilities(crate::catalog::ship_facilities::ShipArgs),
    /// Prints Arena Commander spawn rules and ordered loadout presets as JSON.
    #[command(after_help = QUERY_PROVENANCE_HELP)]
    SpawnLoadoutPresets(crate::catalog::query_output::LocalizedRecordArgs),
    /// Writes the reduced Basetool catalog as compressed JSON.
    Basetool(crate::catalog_basetool::BasetoolArgs),
    /// Prints the JSON Schema (draft 2020-12) of the selected catalog profile.
    Schema(CatalogSchemaArgs),
}

#[derive(Debug, Args)]
pub(crate) struct CatalogSchemaArgs {
    /// Selects the standard or reduced Basetool wire format.
    #[arg(long, value_enum, default_value_t = CatalogSchemaProfile::Standard)]
    pub(crate) profile: CatalogSchemaProfile,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CatalogSchemaProfile {
    Standard,
    Basetool,
}
