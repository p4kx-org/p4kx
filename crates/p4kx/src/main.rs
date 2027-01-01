// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! `p4kx`, the command-line interface of P4KX.

mod actionmap;
mod armour;
mod armour_glb;
mod armour_loadout;
mod audio;
mod bnk;
mod bnk_objects;
mod bnk_objects_text;
mod catalog;
mod catalog_basetool;
mod catalog_failure_json;
mod catalog_input;

mod catalog_json;
mod catalog_json_shops;
mod catalog_json_slugs;
mod catalog_size;
mod catalog_summary;
mod channels;
mod character_package;
mod chf;
mod chf_diff;
mod chf_diff_origins;
mod chf_diff_text;
mod chf_diff_text_output;
mod chf_glb;
mod chf_names;
mod chf_origin_fields;
mod chf_origin_io;
mod chunks;
mod cli;
mod cli_actionmap;
mod cli_armour;
mod cli_audio;
mod cli_bnk;
mod cli_bnk_objects;
mod cli_catalog;
mod cli_channels;
mod cli_character;
mod cli_chf;
mod cli_chunks;
mod cli_conflict;
mod cli_convert;
mod cli_coverage;
mod cli_cryxml;
mod cli_dcb;
mod cli_dcb_fields;
mod cli_entity;
mod cli_extract;
mod cli_grep;
mod cli_hologram;
mod cli_interior;
mod cli_key;
mod cli_loc;
mod cli_media;
mod cli_model;
mod cli_output;
mod cli_package_mesh;
mod cli_prefab;
mod cli_provenance;
mod cli_ships;
mod cli_socpak;
mod cli_ui;
mod cli_verify;
mod cli_wwise;
mod compare;
mod compare_schema;
mod container_selection;
mod convert;
mod coverage;
mod coverage_json;
mod cryxml;
mod cryxml_origins;
mod dataforges;
mod dcb;
mod dcb_export;
mod dcb_fields;
mod dcb_fields_json;
mod dcb_fields_out;
mod dcb_fields_source_proof;
mod dcb_query;
mod dcb_refs;
mod dcb_refs_json;
mod dcb_refs_table;
mod dcb_tags;
mod dcb_tags_json;
mod dcb_tags_table;
mod diff;
mod entity;
mod entity_audio;
mod entity_glb;
mod entity_glb_animation;
mod entity_glb_body;
mod entity_glb_json;
mod entity_glb_placements;
mod entity_glb_report;
mod entity_ignored;
mod entity_json;
mod entity_outfit;
mod entity_package;
mod entity_root;
mod entity_vehicle;
mod entry_listing_json;
mod exit;
mod extract;
mod extract_report;
mod failure_report;
mod file_receipt;
mod filter_pair;
mod forge_input;
mod grep;
mod grep_json;
mod grep_table;
mod guard;
mod info;
mod interior_forge;
mod interior_glb;
mod interior_package;
mod interior_source;
mod issues;
mod json;
mod key;
mod key_note;
mod launcher_discovery;
mod layers_json;
mod list;
mod loc;
mod media;
mod model;
mod model_animations;
mod model_bones;
mod model_glb;
mod model_info;
mod model_text;
mod no_match;
mod notice;
mod prefab;
mod progress;
mod query_file;
mod query_rows;
mod query_table;
mod query_text_position;
mod renamed_report;
mod scene_report_origins;
mod ships;
mod socpak;
mod starmap_surfaces;
mod test_build;
mod texture;
mod texture_image;
mod texture_info_origin;
mod ui;
mod ui_asset_origins;
mod ui_extract;
mod ui_hologram;
mod ui_json;
mod ui_render;
mod ui_render_origins;
mod ui_screen_render;
mod ui_screens;
mod update_status;
mod verify;
mod wwise;
mod wwise_events;
mod wwise_extract;
mod wwise_json;
mod wwise_txtp;

use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;

use crate::cli::{CatalogArgs, CatalogCommand, Cli, Command};
use crate::cli_armour::ArmourAction;
use crate::cli_media::{MediaAction, MediaArgs};
use crate::cli_provenance::ProvenanceArg;

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(code) = prepare_command(&cli) {
        return code;
    }
    let json = cli.json;
    let given = key::Given {
        key: cli.archive_key.clone(),
        file: cli.key_file.clone(),
    };
    let result = dispatch(cli.command, json, cli.provenance, &given);
    let code = match result {
        Ok(code) => code,
        Err(error) if is_broken_pipe(&error) => ExitCode::from(exit::SUCCESS),
        Err(error) => {
            report(&error);
            exit::for_error(&error)
        }
    };
    key_note::print();
    code
}

fn prepare_command(cli: &Cli) -> Result<(), ExitCode> {
    if matches!(cli.command, Command::CheckUpdate) {
        return Ok(());
    }
    if let Err(error) = p4kx_extraction::check_runtime_prerequisites() {
        report(&anyhow::Error::new(error));
        return Err(ExitCode::from(exit::PARTIAL_FAILURE));
    }
    if matches!(
        cli.command,
        Command::Catalog(CatalogArgs {
            command: Some(CatalogCommand::Schema(_)),
            ..
        }) | Command::Media(MediaArgs {
            action: MediaAction::Schema { .. },
        })
    ) {
        return Ok(());
    }
    guard::protect_installations();
    if !matches!(cli.command, Command::Key(_)) {
        guard::start_game_check();
    }
    key::init(cli).map_err(|error| {
        report(&error);
        exit::for_error(&error)
    })
}

fn report(error: &anyhow::Error) {
    let mut stderr = io::stderr().lock();
    let _ignored = writeln!(stderr, "error: {error:#}");
    let key_hint = key::hint(error);
    if key_hint.is_some() {
        key_note::suppress();
    }
    if let Some(hint) = key_hint
        .or_else(|| no_match::no_match_hint(error))
        .or_else(|| catalog::hint(error))
    {
        let _ignored = writeln!(stderr, "hint: {hint}");
    }
}

fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
}

/// Runs `command` and returns how it ended.
fn dispatch(
    command: Command,
    json: bool,
    mode: ProvenanceArg,
    given: &key::Given,
) -> anyhow::Result<ExitCode> {
    let success = |()| ExitCode::from(exit::SUCCESS);
    if matches!(
        &command,
        Command::Extract(_)
            | Command::Convert(_)
            | Command::Ships(_)
            | Command::Interior(_)
            | Command::StarmapSurfaces(_)
            | Command::Character(_)
            | Command::Media(MediaArgs {
                action: MediaAction::Export(_)
            })
    ) || matches!(&command, Command::Armour(args) if matches!(args.action, ArmourAction::Glb(_)))
    {
        mode.checked()?;
    }
    match command {
        Command::CheckUpdate => update_status::write(json).map(success),
        Command::List(args) => list::run(&args, json, mode).map(success),
        Command::Search(args) => list::search(&args, json, mode).map(success),
        Command::Extract(args) => extract::run(&args, json),
        Command::Convert(args) => convert::run(&args, json),
        Command::Verify(args) => verify::run(&args, json, mode),
        Command::Channels(args) => channels::run(&args, json).map(success),
        Command::Info(args) => info::run(&args, json, mode).map(success),
        Command::Dcb(args) => dcb::run(&args, json, mode),
        Command::Grep(args) => grep::run(&args, json, mode),
        Command::Catalog(args) => catalog::run(&args, json, mode),
        Command::Media(args) => media::run(&args, json),
        Command::Coverage(args) => coverage::run(&args, json, mode),
        Command::Ships(args) => ships::run(&args, json),
        Command::Entity(args) => entity::run(&args, json, mode),
        Command::Interior(args) => cli_interior::dispatch(args.action, json).map(success),
        Command::StarmapSurfaces(args) => starmap_surfaces::run(&args, json).map(success),
        Command::Prefab(args) => prefab::run(&args, json, mode).map(success),
        Command::Armour(args) => armour::run(&args, json).map(success),
        Command::Character(args) => character_package::run(&args, json).map(success),
        Command::Loc(args) => loc::run(&args, json, mode),
        Command::ActionMap(args) => actionmap::run(&args, json, mode),
        Command::Compare(args) => Ok(compare::run(&args, json, mode).unwrap_or_else(|error| {
            report(&error);
            exit::for_compare_error(&error)
        })),
        Command::CryXml(args) => {
            if args.out.is_some() || args.origin_stderr || args.origin_out.is_some() {
                mode.checked()?;
            }
            cryxml::run(&args, json).map(success)
        }
        Command::Texture(args) => texture::run(&args, json, mode).map(success),
        Command::Audio(args) => audio::run(&args, json, mode).map(success),
        Command::Bnk(args) => bnk::run(&args, json, mode),
        Command::Ui(args) => ui::run(&args, json, mode),
        Command::Socpak(args) => socpak::run(&args, json, mode),
        Command::Chf(args) => chf::run(&args, json, mode),
        Command::Chunks(args) => chunks::run(&args, json, mode).map(success),
        Command::Wwise(args) => wwise::run(&args, json, mode),
        Command::Model(args) => model::run(&args, json, mode).map(success),
        Command::Key(args) => key::run(&args, given, json).map(success),
    }
}
