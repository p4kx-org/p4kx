// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ffi::OsStr;
use std::path::Path;

use anyhow::{Context, Result};
use p4kx_assembly::character::{CHF_SIZE, Character, Chf};
use p4kx_assembly::{
    AnimationFolders, ArchiveFiles, ArchiveModels, Armour, AssemblyOptions, BodyVariant,
    CoveredBodyZones, Expressions, ForgeItems, ForgePalettes, Head, LoadoutResolver, Piece,
    character_animations_with_clip_evidence,
};
use p4kx_blender::{
    CharacterScene, PackageInfo, PackageSummary, PackageWriteContext, check_output_with_context,
    write_character_package_with_context,
};
use p4kx_channels::channel_name;
use p4kx_extraction::{
    Archive, CancelToken, DataForge, DataForgeEntry, GlbOptions, MaterialMode, is_same_file,
};

use crate::armour_loadout::{Files, Selection};
use crate::chf::{InvalidChf, read_capped};
use crate::chf_glb::{expressions_choice, failure};
use crate::cli_armour::BodyArg;
use crate::cli_character::{
    BodyZonesArg, CharacterAction, CharacterArgs, CharacterOutputArgs, CharacterPackageArgs,
};
use crate::cli_chf::ChfMaterialsArg;
use crate::entity_glb::GlbOutputIsArchive;
use crate::entity_package::build_info;
use crate::extract::cancel_on_interrupt;

mod default_chf;
mod report;

pub(crate) use default_chf::exit_code as default_chf_exit_code;

#[path = "character_source.rs"]
mod source;

/// Runs a `p4kx character` subcommand.
pub(crate) fn run(args: &CharacterArgs, as_json: bool) -> Result<()> {
    match &args.action {
        CharacterAction::Package(args) => package(args, as_json),
        CharacterAction::Source(args) => source::run(args),
    }
}

fn glb_options(args: &CharacterOutputArgs) -> GlbOptions {
    let mode = match args.materials {
        ChfMaterialsArg::Colours => MaterialMode::Colours,
        ChfMaterialsArg::Textures => MaterialMode::Textures,
    };
    let glb = GlbOptions::default()
        .with_lod(args.lod)
        .with_materials(mode)
        .with_texture_mip(args.texture_mip);
    if args.no_vertex_colours {
        glb.without_vertex_colours()
    } else {
        glb
    }
}

fn assembly_options(args: &CharacterOutputArgs) -> AssemblyOptions {
    let policy = match args.body_zones {
        None | Some(BodyZonesArg::Masked) => CoveredBodyZones::Hide,
        Some(BodyZonesArg::Intact) => CoveredBodyZones::Keep,
    };
    AssemblyOptions::default()
        .with_lod(args.lod)
        .with_covered_body_zones(policy)
}

fn package(args: &CharacterPackageArgs, as_json: bool) -> Result<()> {
    if is_same_file(&args.out, &args.archive) {
        return Err(GlbOutputIsArchive(args.out.clone()).into());
    }
    let character = args.chf.as_deref().map(read_character).transpose()?;
    let archive = crate::key::open(&args.archive)?;
    let cancel = cancel_on_interrupt()?;
    let protection = p4kx_extraction::ArchiveWriteProtection::new(archive.path(), cancel.flag())?;
    let context = PackageWriteContext::new(&protection, cancel.flag());

    check_output_with_context(&args.out, &context)?;
    let default = select_default_chf(args, &archive, &cancel)?;
    let character = character
        .as_ref()
        .or_else(|| default.as_ref().map(|input| &input.chf.character));
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = Files::open(ArchiveFiles::new(&archive), args.loadout.as_deref())?;
    let (mut selection, head) = select_character(args, &entry, &forge, &files, character)?;
    if let Some((default, head)) = default.as_ref().zip(head.as_ref()) {
        default.check_rig(head.variant())?;
    }
    let (variant, pieces) = worn(args, &mut selection, head.as_ref());
    let models = character_models(&archive, &pieces);
    let armour = Armour::build_with_palettes(
        variant,
        &pieces,
        &models,
        &ForgePalettes::new(&forge),
        &assembly_options(&args.output),
    )?;
    let folders = animation_folders(args, &selection, &models, variant);
    let found = character_animations_with_clip_evidence(
        &models,
        variant,
        (&args.animations, &args.animation_sources),
        &folders,
    )?;
    let animated = armour.animate_with_clip_evidence(&found, &models);

    let name = name_of(args, variant);
    let chf_name =
        origin_chf_name(args).or_else(|| default.as_ref().and_then(default_chf::Selected::name));
    let scene = CharacterScene::new(&name, &armour, &animated)
        .with_origin(chf_name, args.loadout.as_deref());
    let summary = store(args, &archive, &models, scene, &context)?;

    let shown = report::Shown {
        archive: archive.path(),
        args,
        name: &name,
        head: head.as_ref(),
        default_chf: default.as_ref().map(|input| &input.origin),
        variant,
        selection: &selection,
        armour: &armour,
        found: found.set(),
    };
    report::print(&shown, &summary, as_json)?;
    failure(&armour, &args.out).map_or(Ok(()), Err)
}

fn select_default_chf(
    args: &CharacterPackageArgs,
    archive: &Archive,
    cancel: &CancelToken,
) -> Result<Option<default_chf::Selected>> {
    if !args.default_chf {
        return Ok(None);
    }
    let variant = args
        .body
        .map(BodyVariant::from)
        .context("--default-chf requires --body")?;
    default_chf::read(archive, variant, cancel).map(Some)
}

fn select_character<'a>(
    args: &'a CharacterPackageArgs,
    entry: &DataForgeEntry,
    forge: &DataForge<'_>,
    files: &Files<'_>,
    character: Option<&Character>,
) -> Result<(Selection<'a>, Option<Head>)> {
    let mut resolver = LoadoutResolver::new(forge)
        .with_forge_entry(entry)
        .with_files(files);
    let expressions = expressions_choice(&args.expressions, args.no_expressions);
    let selection = Selection::gather(
        &mut resolver,
        files,
        (&args.pieces, args.loadout.as_deref()),
        &expressions,
    )?;
    let head = character
        .map(|character| dress(&expressions, character, &mut resolver))
        .transpose()?;
    Ok((selection, head))
}

fn character_models<'archive>(
    archive: &'archive Archive,
    pieces: &[Piece],
) -> ArchiveModels<'archive> {
    let models = ArchiveModels::new(archive);
    if pieces.iter().any(Piece::has_port_mount) {
        models.with_model_node_sources()
    } else {
        models
    }
}

fn origin_chf_name(args: &CharacterPackageArgs) -> Option<&str> {
    args.chf
        .as_deref()
        .and_then(Path::file_name)
        .and_then(OsStr::to_str)
}

/// Returns the body variant and the pieces to wear: the CHF's head decides the body and takes the
/// place of the head a Loadout gives, else `--body`, else the Loadout's head, else the male body.
fn worn(
    args: &CharacterPackageArgs,
    selection: &mut Selection<'_>,
    head: Option<&Head>,
) -> (BodyVariant, Vec<Piece>) {
    let variant = head
        .map(Head::variant)
        .or_else(|| args.body.map(BodyVariant::from))
        .or_else(|| selection.variant())
        .unwrap_or_else(|| BodyVariant::from(BodyArg::Male));
    let mut pieces = std::mem::take(&mut selection.pieces);
    if let Some(head) = head {
        if let Some(npc) = &selection.head {
            pieces.retain(|piece| !npc.pieces().contains(piece));
        }
        pieces.extend(head.pieces().iter().cloned());
    }
    (variant, pieces)
}

fn animation_folders(
    args: &CharacterPackageArgs,
    selection: &Selection<'_>,
    models: &ArchiveModels<'_>,
    variant: BodyVariant,
) -> AnimationFolders {
    if !args.animation_folders.is_empty() {
        return AnimationFolders::only(&args.animation_folders);
    }
    selection
        .head
        .as_ref()
        .and_then(|head| head.folder())
        .map_or_else(AnimationFolders::default, |folder| {
            AnimationFolders::of_npc(models, variant, folder)
        })
}

fn store(
    args: &CharacterPackageArgs,
    archive: &Archive,
    models: &ArchiveModels<'_>,
    scene: CharacterScene<'_>,
    context: &PackageWriteContext<'_>,
) -> Result<PackageSummary> {
    let info = PackageInfo::new(channel_name(archive.path()), build_info(archive)?);
    let textures = models.textures();
    let context = args
        .output
        .presentation
        .apply(archive, context.with_archive_texture_source(&textures));
    let scene = if args.output.body_zones.is_some() {
        scene.with_body_zones()
    } else {
        scene
    };
    Ok(write_character_package_with_context(
        &scene,
        &textures,
        &glb_options(&args.output),
        &info,
        &args.out,
        &context,
    )?)
}

fn read_character(path: &Path) -> Result<Character> {
    let bytes = read_capped(path, CHF_SIZE as u64)?;
    Ok(Chf::read_character(&bytes).map_err(|source| InvalidChf {
        path: path.to_owned(),
        source,
    })?)
}

fn dress(
    expressions: &Expressions,
    character: &Character,
    resolver: &mut LoadoutResolver<'_>,
) -> Result<Head> {
    Ok(Head::dressed(character, &mut ForgeItems::new(resolver))?.with_expressions(expressions))
}

fn name_of(args: &CharacterPackageArgs, variant: BodyVariant) -> String {
    args.name
        .clone()
        .or_else(|| {
            args.chf
                .as_ref()
                .and_then(|path| path.file_stem())
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| variant.code().to_owned())
}
