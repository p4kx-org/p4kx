// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, ValueEnum};
use p4kx_blender::starmap::{ColourDetail, SurfacePack};
use p4kx_blender::{PackageInfo, PackageWriteContext};
use p4kx_extraction::{ArchiveWatch, ArchiveWriteProtection, write_replacing_io_protected};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum System {
    Stanton,
    Pyro,
    Nyx,
}

impl System {
    const fn name(self) -> &'static str {
        match self {
            Self::Stanton => "stanton",
            Self::Pyro => "pyro",
            Self::Nyx => "nyx",
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct SurfaceArgs {
    /// Path of the Data.p4k Archive.
    archive: PathBuf,
    /// Limit the export to one star system.
    #[arg(long)]
    system: Option<System>,
    /// Also embed the full-resolution colour image of each planet and moon.
    #[arg(long)]
    native_colour: bool,
    /// Destination JSON file, replaced only on success.
    #[arg(long)]
    out: PathBuf,
}

pub(crate) fn run(args: &SurfaceArgs, json: bool) -> Result<()> {
    let archive = crate::key::open(&args.archive)?;
    crate::issues::warn(&archive)?;
    let watch = ArchiveWatch::new(&archive);
    let cancel = crate::extract::cancel_on_interrupt()?;
    let protection = ArchiveWriteProtection::new(archive.path(), cancel.flag())?;
    protection.ensure_writable(&args.out, cancel.flag())?;
    let context = PackageWriteContext::new(&protection, cancel.flag());
    let info = PackageInfo::new(
        p4kx_channels::channel_name(archive.path()),
        crate::entity_package::build_info(&archive)?,
    );
    let systems = args
        .system
        .as_ref()
        .map_or_else(System::value_variants, std::slice::from_ref);
    let names: Vec<_> = systems.iter().map(|s| s.name()).collect();
    let detail = if args.native_colour {
        ColourDetail::Native
    } else {
        ColourDetail::Compact
    };
    let pack = SurfacePack::render(&archive, info, &names, detail, &context)?;
    write_replacing_io_protected(&args.out, Some(&protection), Some(&cancel), |writer| {
        serde_json::to_writer(&mut *writer, &pack)?;
        writeln!(writer)?;
        watch.check().map_err(io::Error::other)
    })?;
    if json {
        crate::json::print(
            &serde_json::json!({"bodies":pack.count(), "out": crate::json::path(&args.out)}),
        )?;
    } else {
        writeln!(
            io::stdout().lock(),
            "Exported {} surfaces to {}",
            pack.count(),
            args.out.display()
        )?;
    }
    Ok(())
}
