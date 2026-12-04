// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use p4kx_extraction::{DataForgeEntry, ProvenanceMode};
use p4kx_screens::{CanvasBindings, canvas_record_index};

use crate::{exit, json};

pub(super) fn run(
    path: &Path,
    canvas: &str,
    as_json: bool,
    mode: ProvenanceMode,
) -> Result<ExitCode> {
    let archive = crate::key::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let index = match canvas.parse::<u32>() {
        Ok(index) => index,
        Err(_) => canvas_record_index(&forge, canvas)?,
    };
    let bindings = CanvasBindings::read_with_provenance_mode(&entry, &forge, index, mode)?;
    if as_json {
        json::print(&bindings)?;
    } else if let Err(error) = print(&bindings)
        && error.kind() != io::ErrorKind::BrokenPipe
    {
        return Err(error.into());
    }
    Ok(ExitCode::from(exit::SUCCESS))
}

fn print(bindings: &CanvasBindings) -> io::Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "{}  {}  {}",
        bindings.record_index, bindings.guid, bindings.record_path
    )?;
    for (name, value) in &bindings.declarations {
        writeln!(out, "{name}  {value}")?;
    }
    out.flush()
}
